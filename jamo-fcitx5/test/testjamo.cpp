// testfrontend で fcitx5 を起動し、キー列 → 確定文字列を検証する E2E テスト
#include <filesystem>
#include <fstream>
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

// 引数 --no-dict を付けると辞書が無いときの、--bad-dict を付けると辞書が
// 読めないときの動きを確かめる
int main(int argc, char **argv0) {
    const std::string mode = argc > 1 ? argv0[1] : "";
    std::string dictError;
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
        setenv("JAMO_DICT", TESTING_DICT, 1);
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
    instance.eventDispatcher().schedule([&instance, &dictError]() {
        dictError.empty() ? run(&instance)
                          : runWithoutDict(&instance, dictError);
        instance.exit();
    });
    instance.exec();
    return 0;
}
