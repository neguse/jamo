// testfrontend で fcitx5 を起動し、キー列 → 確定文字列を検証する E2E テスト
#include <jamo.h>

#include <filesystem>
#include <fstream>
#include <optional>
#include <string>
#include <fcitx-utils/eventdispatcher.h>
#include <fcitx-utils/key.h>
#include <fcitx-utils/log.h>
#include <fcitx-utils/macros.h>
#include <fcitx-utils/testing.h>
#include <fcitx-utils/utf8.h>
#include <fcitx/addonmanager.h>
#include <fcitx/candidatelist.h>
#include <fcitx/inputmethodgroup.h>
#include <fcitx/inputmethodmanager.h>
#include <fcitx/inputpanel.h>
#include <fcitx/instance.h>
#include "testfrontend_public.h"
#include "testdir.h"

using namespace fcitx;

namespace {

struct Harness {
    Instance *instance;
    AddonInstance *frontend;
    ICUUID uuid;

    bool key(const Key &k) {
        return frontend->call<ITestFrontend::sendKeyEvent>(uuid, k, false);
    }
    void type(const std::string &s) {
        for (char c : s) {
            FCITX_ASSERT(key(Key(static_cast<KeySym>(c)))) << c;
        }
    }
    void expect(const std::string &s) {
        frontend->call<ITestFrontend::pushCommitExpectation>(s);
    }
    InputContext *ic() {
        return instance->inputContextManager().findByUUID(uuid);
    }
    // preedit のうち強調表示 (フォーカス文節) の部分
    std::string focused() {
        const auto &text = ic()->inputPanel().clientPreedit();
        std::string out;
        for (size_t i = 0; i < text.size(); i++) {
            if (text.formatAt(i).test(TextFormatFlag::HighLight)) {
                out += text.stringAt(i);
            }
        }
        return out;
    }
};

// keyboard-us と jamo を並べ、入力コンテキストを作って jamo に切り替える
Harness start(Instance *instance) {
    auto group = instance->inputMethodManager().currentGroup();
    group.inputMethodList().clear();
    group.inputMethodList().push_back(InputMethodGroupItem("keyboard-us"));
    group.inputMethodList().push_back(InputMethodGroupItem("jamo"));
    group.setDefaultInputMethod("");
    instance->inputMethodManager().setGroup(group);

    auto *frontend = instance->addonManager().addon("testfrontend");
    Harness h{instance, frontend,
              frontend->call<ITestFrontend::createInputContext>("testapp")};
    // text-input-v3 のクライアントと同じく preedit を自前で描く
    h.ic()->setCapabilityFlags(CapabilityFlag::Preedit);
    FCITX_ASSERT(h.key(Key("Control+space")));
    FCITX_ASSERT(instance->inputMethod(h.ic()) == "jamo");
    return h;
}

// 辞書を使えないときは、切り替えたときとキーを打ったときに補助テキストで理由を知らせ、
// キーはアプリへ通す
void runWithoutDict(Instance *instance, const std::string &message) {
    Harness h = start(instance);
    auto aux = [&h] { return h.ic()->inputPanel().auxUp().toString(); };
    FCITX_ASSERT(aux() == message) << aux();
    h.ic()->inputPanel().reset();
    FCITX_ASSERT(!h.key(Key(FcitxKey_a)));
    FCITX_ASSERT(aux() == message) << aux();
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().empty());
    FCITX_ASSERT(!h.key(Key(FcitxKey_Return)));
    // 切り替えて離れたら消す
    FCITX_ASSERT(h.key(Key("Control+space")));
    FCITX_ASSERT(instance->inputMethod(h.ic()) == "keyboard-us");
    FCITX_ASSERT(aux().empty()) << aux();
    h.frontend->call<ITestFrontend::destroyInputContext>(h.uuid);
}

// 変換モデルを開けないときは、切り替えたときに補助テキストで知らせ、変換はモデルなしで動く
void runWithBadModel(Instance *instance, const std::string &message) {
    Harness h = start(instance);
    auto aux = [&h] { return h.ic()->inputPanel().auxUp().toString(); };
    FCITX_ASSERT(aux() == message) << aux();
    h.expect("今日はいい天気ですね");
    h.type("kyouhaiitenkidesune");
    // 打ち始めたら消える
    FCITX_ASSERT(aux().empty()) << aux();
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));
    h.frontend->call<ITestFrontend::destroyInputContext>(h.uuid);
}

// 左文脈で変換結果が変わる読み。変換モデルが左文脈を受け取っているかを、これで見分ける
struct Scenario {
    std::string before;  // 先に打つローマ字
    std::string reading; // 続けて打つローマ字
    std::string left;    // before を変換した結果
    std::string with;    // left を左文脈にして reading を変換した結果
    std::string without; // 左文脈なしで reading を変換した結果
};

// アドオンを通さずに、左文脈 left でローマ字を変換した結果
std::string converted(jamo_engine_t *engine, const std::string &left,
                      const std::string &romaji) {
    jamo_session_t *session = jamo_session_new(engine);
    jamo_session_set_left_context(session, left.c_str());
    for (char c : romaji) {
        jamo_session_feed(session, static_cast<uint32_t>(c));
    }
    jamo_session_convert(session, 45);
    const char *preedit = jamo_session_preedit(session);
    std::string out = preedit ? preedit : "";
    jamo_session_free(session);
    return out;
}

// このモデルで使える Scenario を探す。どの読みも左文脈で結果が変わらなければ無い
std::optional<Scenario> findScenario(const std::string &dict,
                                     const std::string &model) {
    jamo_engine_t *engine = jamo_engine_open(dict.c_str());
    FCITX_ASSERT(engine);
    FCITX_ASSERT(jamo_engine_load_model(engine, model.c_str()) == JAMO_OK);
    std::optional<Scenario> found;
    for (auto [before, reading] :
         {std::pair{"o-kesutorano", "kouen"}, std::pair{"okasino", "ame"},
          std::pair{"netuga", "atui"}}) {
        Scenario sc{before, reading, converted(engine, "", before), "", ""};
        sc.with = converted(engine, sc.left, reading);
        sc.without = converted(engine, "", reading);
        if (sc.with != sc.without) {
            found = sc;
            break;
        }
    }
    jamo_engine_free(engine);
    return found;
}

// 変換モデルに渡る左文脈を確かめる
void runWithModel(Instance *instance, const Scenario &sc) {
    Harness h = start(instance);
    auto preedit = [&h] {
        return h.ic()->inputPanel().clientPreedit().toString();
    };
    // before を変換して確定する (左文脈が空のときに呼ぶ)
    auto commitBefore = [&] {
        h.expect(sc.left);
        h.type(sc.before);
        FCITX_ASSERT(h.key(Key(FcitxKey_space)));
        FCITX_ASSERT(preedit() == sc.left) << preedit();
        FCITX_ASSERT(h.key(Key(FcitxKey_Return)));
    };
    // reading を変換した結果を確かめて、入力を捨てる
    auto convertsTo = [&](const std::string &expected) {
        h.type(sc.reading);
        FCITX_ASSERT(h.key(Key(FcitxKey_space)));
        FCITX_ASSERT(preedit() == expected) << preedit() << " / " << expected;
        FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
        FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
        FCITX_ASSERT(preedit().empty());
    };

    // カーソルの前の文字列を教えないアプリでは、確定してきた文字列が左文脈になる
    commitBefore();
    convertsTo(sc.with);
    // 入力を捨てても、修飾キーを押しても、左文脈は残る。
    // 左 Shift は fcitx5 が入力メソッドの切り替えに使い、アドオンまで来ないので、右で確かめる
    convertsTo(sc.with);
    FCITX_ASSERT(!h.key(Key(FcitxKey_Shift_R)));
    convertsTo(sc.with);
    // アプリへ渡したキー (カーソル移動など) のあとは、左文脈なし
    FCITX_ASSERT(!h.key(Key(FcitxKey_Left)));
    convertsTo(sc.without);
    // アプリが入力のやり直しを求めたあとも、左文脈なし
    commitBefore();
    h.ic()->reset();
    convertsTo(sc.without);
    // 入力メソッドを切り替えて戻ったあとも、左文脈なし
    commitBefore();
    FCITX_ASSERT(h.key(Key("Control+space")));
    FCITX_ASSERT(h.key(Key("Control+space")));
    FCITX_ASSERT(instance->inputMethod(h.ic()) == "jamo");
    convertsTo(sc.without);

    // カーソルの前の文字列を教えるアプリでは、それが左文脈になる
    h.ic()->setCapabilityFlags(CapabilityFlags{
        CapabilityFlag::Preedit, CapabilityFlag::SurroundingText});
    auto surround = [&h](const std::string &text, size_t cursor,
                         size_t anchor) {
        h.ic()->surroundingText().setText(text, cursor, anchor);
        h.ic()->updateSurroundingText();
    };
    const size_t at = utf8::length(sc.left);
    surround(sc.left + "あとの文", at, at);
    convertsTo(sc.with);
    // 選択範囲は打った文字で置き換わるので、左文脈はその前まで
    surround(sc.left, at, 0);
    convertsTo(sc.without);
    surround(sc.left, 0, at);
    convertsTo(sc.without);
    // アプリがカーソルの前に何も無いと言えば、確定してきた文字列があっても左文脈なし
    surround("", 0, 0);
    commitBefore();
    convertsTo(sc.without);

    h.frontend->call<ITestFrontend::destroyInputContext>(h.uuid);
}

void run(Instance *instance) {
    Harness h = start(instance);
    auto *frontend = h.frontend;

    // 空のときの Enter はアプリへ通す
    FCITX_ASSERT(!h.key(Key(FcitxKey_Return)));

    // ひらがなのまま確定
    h.expect("にほんご");
    h.type("nihongo");
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "にほんご")
        << h.ic()->inputPanel().clientPreedit().toString() << " / "
        << h.ic()->inputPanel().preedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // 連文節変換
    h.expect("今日はいい天気ですね");
    h.type("kyouhaiitenkidesune");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // カーソルの前の文字列を教えるアプリでも、変換モデルが無ければ変換は同じ
    h.ic()->setCapabilityFlags(CapabilityFlags{
        CapabilityFlag::Preedit, CapabilityFlag::SurroundingText});
    h.ic()->surroundingText().setText("昨日は雨。明日は晴れ。", 5, 5);
    h.ic()->updateSurroundingText();
    h.expect("今日はいい天気ですね");
    h.type("kyouhaiitenkidesune");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));
    h.ic()->setCapabilityFlags(CapabilityFlag::Preedit);

    // Escape で入力を破棄し、次の Enter はアプリへ通す
    h.type("abc");
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().empty());
    FCITX_ASSERT(!h.key(Key(FcitxKey_Return)));

    // F7 でカタカナ
    h.expect("カナ");
    h.type("kana");
    FCITX_ASSERT(h.key(Key(FcitxKey_F7)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // F10 で打鍵したローマ字に戻す
    h.expect("kana");
    h.type("kana");
    FCITX_ASSERT(h.key(Key(FcitxKey_F10)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // Shift+← でフォーカス文節を縮める
    h.type("kyouhaiitenkidesune");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    auto before = h.focused();
    FCITX_ASSERT(h.key(Key("Shift+Left")));
    auto after = h.focused();
    FCITX_ASSERT(utf8::length(after) + 1 == utf8::length(before))
        << before << " -> " << after;
    h.expect(h.ic()->inputPanel().clientPreedit().toString());
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // 変換前の Shift+←/→ はアプリへ通さず、← / → と同じくカーソルを動かす
    h.type("kyouha");
    FCITX_ASSERT(h.key(Key("Shift+Left")));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().cursor() == 9)
        << h.ic()->inputPanel().clientPreedit().cursor();
    FCITX_ASSERT(h.key(Key("Shift+Right")));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().cursor() == 12)
        << h.ic()->inputPanel().clientPreedit().cursor();
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // 大文字始まりは英字のまま
    h.expect("Rust");
    h.type("Rust");
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // 最初の Space は変換のみ。次の Space で一覧を出して次候補へ進み、数字キーで選ぶ
    h.type("kyou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(!h.ic()->inputPanel().candidateList());
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    auto list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list && list->size() >= 2);
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() ==
                 list->candidate(1).text().toString());
    // 文節が 1 つなら、数字キーで選んだ候補をそのまま確定する
    auto first = list->candidate(0).text().toString();
    h.expect(first);
    FCITX_ASSERT(h.key(Key(FcitxKey_1)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().empty());

    // 後ろに文節があれば、選んで一覧を閉じ、次の文節へ進む。最後の文節で選ぶと確定する
    h.type("kyouhaiitenkidesune");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    auto firstClause = h.focused();
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.focused() != firstClause);
    FCITX_ASSERT(h.key(Key(FcitxKey_1)));
    FCITX_ASSERT(!h.ic()->inputPanel().candidateList());
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() ==
                 "今日はいい天気ですね")
        << h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.focused() != firstClause && !h.focused().empty());
    for (int i = 0; i < 10; i++) {
        FCITX_ASSERT(h.key(Key(FcitxKey_Right)));
    }
    FCITX_ASSERT(h.key(Key(FcitxKey_Down)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Up)));
    FCITX_ASSERT(h.ic()->inputPanel().candidateList());
    h.expect("今日はいい天気ですね");
    FCITX_ASSERT(h.key(Key(FcitxKey_1)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().empty());

    // 一覧のページにある候補より大きい数字は、何もせずに受け取る
    h.type("Rust");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list && list->size() == 4) << list->size();
    FCITX_ASSERT(h.key(Key(FcitxKey_9)));
    FCITX_ASSERT(h.ic()->inputPanel().candidateList());
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "Ｒｕｓｔ");
    h.expect("rust");
    FCITX_ASSERT(h.key(Key(FcitxKey_3)));

    // 文節移動で一覧を閉じる
    h.type("kyouhaiitenkidesune");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Down)));
    FCITX_ASSERT(h.ic()->inputPanel().candidateList());
    FCITX_ASSERT(h.key(Key(FcitxKey_Right)));
    FCITX_ASSERT(!h.ic()->inputPanel().candidateList());
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // 変換中の文字入力は確定して次の入力を始める
    h.type("kyou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    h.expect(h.ic()->inputPanel().clientPreedit().toString());
    h.expect("あ");
    h.type("a");
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // 入力中の Shift+Space / Shift+変換 は変換を始める (読みに空白を入れない)
    h.type("kyou");
    FCITX_ASSERT(h.key(Key("Shift+space")));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "今日")
        << h.ic()->inputPanel().clientPreedit().toString();
    // 変換中の Shift+Space / Shift+変換 は前の候補へ戻る
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list && list->size() >= 3);
    auto second = list->candidate(1).text().toString();
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == second);
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key("Shift+space")));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == second)
        << h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Henkan, KeyState::Shift)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "今日")
        << h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    h.type("ha");
    FCITX_ASSERT(h.key(Key(FcitxKey_Henkan, KeyState::Shift)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "今日は")
        << h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // 同音語の多い読みは 2 ページ目以降の候補も選べる。PageDown / PageUp は
    // 一覧を出してページ単位で動き、アプリへは渡さない
    h.type("kou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(!h.ic()->inputPanel().candidateList());
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Down)));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list && list->toBulk());
    FCITX_ASSERT(list->toBulk()->totalSize() > 18) << list->toBulk()->totalSize();
    FCITX_ASSERT(list->toPageable()->currentPage() == 1);
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() ==
                 list->toBulk()->candidateFromAll(9).text().toString());
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Down)));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list->toPageable()->currentPage() == 2);
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Up)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Up)));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list->toPageable()->currentPage() == 0);
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() ==
                 list->toBulk()->candidateFromAll(0).text().toString());
    // 先頭ページの PageUp は最後のページへ回る
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Up)));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list->toPageable()->currentPage() ==
                 list->toPageable()->totalPages() - 1);
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    // 入力中の PageDown / PageUp もアプリへ渡さない
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Down)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Page_Up)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // 変換中に合成を始めない文字 (括弧など) を打つと、確定してからアプリへ通す
    h.type("kyou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    h.expect("今日");
    FCITX_ASSERT(!h.key(Key(FcitxKey_parenleft)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().empty());
    // Tab も同じ (preedit に制御文字を入れない)
    h.type("kyou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    h.expect("今日");
    FCITX_ASSERT(!h.key(Key(FcitxKey_Tab)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().empty());
    // 変換中の Delete / Ctrl+D は何もしない (確定せず、アプリの文字も消さない)
    h.type("kyou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    auto converted = h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Delete)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == converted);
    FCITX_ASSERT(h.key(Key("Control+d")));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == converted);
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    // 入力中の Tab は preedit に入れない
    h.type("ka");
    h.key(Key(FcitxKey_Tab));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "か")
        << h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // F10 は打った綴りに戻す (かなからの逆変換の kat にしない)
    h.expect("cat");
    h.type("cat");
    FCITX_ASSERT(h.key(Key(FcitxKey_F10)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // F8 で半角カタカナ
    h.expect("ｶﾞｯｺｳ");
    h.type("gakkou");
    FCITX_ASSERT(h.key(Key(FcitxKey_F8)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Return)));

    // 無変換は ひらがな → 全角カタカナ → 半角カタカナ を巡回する
    h.type("kana");
    FCITX_ASSERT(h.key(Key(FcitxKey_Muhenkan)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "カナ");
    FCITX_ASSERT(h.key(Key(FcitxKey_Muhenkan)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "ｶﾅ");
    FCITX_ASSERT(h.key(Key(FcitxKey_Muhenkan)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "かな");
    FCITX_ASSERT(h.key(Key(FcitxKey_Muhenkan)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "カナ");
    // 変換し直したあとの無変換は全角カタカナから始める
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Muhenkan)));
    FCITX_ASSERT(h.ic()->inputPanel().clientPreedit().toString() == "カナ")
        << h.ic()->inputPanel().clientPreedit().toString();
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // Ctrl+U / I / O / P / T は F6 / F7 / F8 / F9 / F10 と同じ
    h.type("kana");
    auto preedit = [&h] {
        return h.ic()->inputPanel().clientPreedit().toString();
    };
    FCITX_ASSERT(h.key(Key("Control+i")));
    FCITX_ASSERT(preedit() == "カナ") << preedit();
    FCITX_ASSERT(h.key(Key("Control+o")));
    FCITX_ASSERT(preedit() == "ｶﾅ") << preedit();
    FCITX_ASSERT(h.key(Key("Control+u")));
    FCITX_ASSERT(preedit() == "かな") << preedit();
    FCITX_ASSERT(h.key(Key("Control+t")));
    FCITX_ASSERT(preedit() == "kana") << preedit();
    FCITX_ASSERT(h.key(Key("Control+p")));
    FCITX_ASSERT(preedit() == "ｋａｎａ") << preedit();
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));
    FCITX_ASSERT(h.key(Key(FcitxKey_Escape)));

    // 入力中の Ctrl+B / F / A / E / H / D / G は ← / → / Home / End / BackSpace /
    // Delete / Escape と同じ (アプリへ渡さない)
    auto cursor = [&h] {
        return h.ic()->inputPanel().clientPreedit().cursor();
    };
    h.type("kyouha");
    FCITX_ASSERT(h.key(Key("Control+b")));
    FCITX_ASSERT(cursor() == 9) << cursor();
    FCITX_ASSERT(h.key(Key("Control+f")));
    FCITX_ASSERT(cursor() == 12) << cursor();
    FCITX_ASSERT(h.key(Key("Control+a")));
    FCITX_ASSERT(cursor() == 0) << cursor();
    FCITX_ASSERT(h.key(Key("Control+e")));
    FCITX_ASSERT(cursor() == 12) << cursor();
    FCITX_ASSERT(h.key(Key("Control+h")));
    FCITX_ASSERT(preedit() == "きょう") << preedit();
    FCITX_ASSERT(h.key(Key("Control+a")));
    FCITX_ASSERT(h.key(Key("Control+d")));
    FCITX_ASSERT(preedit() == "ょう") << preedit();
    FCITX_ASSERT(h.key(Key("Control+n")));
    FCITX_ASSERT(h.key(Key("Control+g")));
    FCITX_ASSERT(preedit().empty());
    // Ctrl+M / Ctrl+J は Enter と同じ
    h.expect("にほんご");
    h.type("nihongo");
    FCITX_ASSERT(h.key(Key("Control+m")));
    h.expect("今日");
    h.type("kyou");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key("Control+j")));

    // 変換中の Ctrl+A / E (Home / End) は先頭 / 末尾の文節、Ctrl+N は次の候補、
    // Ctrl+H / G は変換取消
    h.type("kyouhaiitenkidesune");
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    auto head = h.focused();
    FCITX_ASSERT(h.key(Key("Control+e")));
    auto tail = h.focused();
    FCITX_ASSERT(tail != head && preedit().ends_with(tail)) << tail;
    FCITX_ASSERT(h.key(Key("Control+a")));
    FCITX_ASSERT(h.focused() == head);
    FCITX_ASSERT(h.key(Key(FcitxKey_End)));
    FCITX_ASSERT(h.focused() == tail);
    FCITX_ASSERT(h.key(Key(FcitxKey_Home)));
    FCITX_ASSERT(h.focused() == head);
    FCITX_ASSERT(h.key(Key("Control+b")));
    FCITX_ASSERT(h.key(Key("Control+f")));
    FCITX_ASSERT(h.focused() != head);
    FCITX_ASSERT(h.key(Key("Control+a")));
    FCITX_ASSERT(h.key(Key("Control+n")));
    list = h.ic()->inputPanel().candidateList();
    FCITX_ASSERT(list && h.focused() == list->candidate(1).text().toString());
    FCITX_ASSERT(h.key(Key("Control+h")));
    FCITX_ASSERT(preedit() == "きょうはいいてんきですね") << preedit();
    FCITX_ASSERT(h.key(Key(FcitxKey_space)));
    FCITX_ASSERT(h.key(Key("Control+g")));
    FCITX_ASSERT(preedit() == "きょうはいいてんきですね") << preedit();
    FCITX_ASSERT(h.key(Key("Control+g")));
    FCITX_ASSERT(preedit().empty());
    // 未入力のときの Ctrl+英字はアプリへ通す
    FCITX_ASSERT(!h.key(Key("Control+a")));

    // 入力中に IME を切り替えると確定される
    h.expect("にほん");
    h.type("nihon");
    FCITX_ASSERT(h.key(Key("Control+space")));
    FCITX_ASSERT(instance->inputMethod(h.ic()) == "keyboard-us");

    frontend->call<ITestFrontend::destroyInputContext>(h.uuid);
}

} // namespace

// 引数 --no-dict を付けると辞書が無いときの、--bad-dict を付けると辞書が読めないときの、--bad-model を付けると変換モデルが読めないときの、--model を付けると変換モデルを使うときの動きを確かめる
int main(int argc, char **argv0) {
    const std::string mode = argc > 1 ? argv0[1] : "";
    std::string dictError;
    std::string modelError;
    std::optional<Scenario> scenario;
    // 辞書は test/ の下のリンクから開く。
    // 変換モデルは辞書と同じ場所から探すので、開発中の辞書の隣に置いたモデルを拾わない
    const std::string dict = TESTING_BINARY_DIR "/test/e2e.dict";
    const std::string model = TESTING_BINARY_DIR "/test/e2e.model";
    std::filesystem::remove(dict);
    std::filesystem::remove(model);
    if (mode == "--no-dict") {
        setenv("JAMO_DICT", TESTING_BINARY_DIR "/test/no-such.dict", 1);
        dictError = "Jamo: 辞書が見つかりません (" TESTING_BINARY_DIR
                    "/test/no-such.dict)";
    } else if (mode == "--bad-dict") {
        std::ofstream(TESTING_BINARY_DIR "/test/bad.dict") << "not a dictionary";
        setenv("JAMO_DICT", TESTING_BINARY_DIR "/test/bad.dict", 1);
        dictError =
            "Jamo: 辞書を開けません (" TESTING_BINARY_DIR "/test/bad.dict)";
    } else if (!std::filesystem::exists(TESTING_DICT)) {
        FCITX_INFO() << "Skipping: dictionary not found " << TESTING_DICT;
        return 77;
    } else {
        std::filesystem::create_symlink(TESTING_DICT, dict);
        setenv("JAMO_DICT", dict.c_str(), 1);
        if (mode == "--bad-model") {
            std::ofstream(model) << "not a model";
            modelError = "Jamo: 変換モデルを開けません (" + model + ")";
        } else if (mode == "--model") {
            if (!std::filesystem::exists(TESTING_MODEL)) {
                FCITX_INFO() << "Skipping: model not found " << TESTING_MODEL;
                return 77;
            }
            std::filesystem::create_symlink(TESTING_MODEL, model);
            if (!(scenario = findScenario(dict, model))) {
                FCITX_INFO() << "Skipping: the left context does not change "
                                "what this model makes of the test readings";
                return 77;
            }
        }
    }
    // 学習データは実行ごとに空から始める
    std::filesystem::remove_all(TESTING_BINARY_DIR "/test/xdg");
    setenv("XDG_DATA_HOME", TESTING_BINARY_DIR "/test/xdg", 1);
    setupTestingEnvironmentPath(TESTING_BINARY_DIR, {"bin"},
                                {TESTING_BINARY_DIR "/test"});
    char arg0[] = "testjamo";
    char arg1[] = "--disable=all";
    char arg2[] = "--enable=testim,testfrontend,jamo";
    char *argv[] = {arg0, arg1, arg2};
    Log::setLogRule("default=5,jamo=5");
    Instance instance(FCITX_ARRAY_SIZE(argv), argv);
    instance.addonManager().registerDefaultLoader(nullptr);
    instance.eventDispatcher().schedule([&]() {
        if (!dictError.empty()) {
            runWithoutDict(&instance, dictError);
        } else if (!modelError.empty()) {
            runWithBadModel(&instance, modelError);
        } else if (scenario) {
            runWithModel(&instance, *scenario);
        } else {
            run(&instance);
        }
        instance.exit();
    });
    instance.exec();
    return 0;
}
