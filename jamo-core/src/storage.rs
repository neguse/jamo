//! ファイルのバイト列の持ち方 (読み込んだ Vec か mmap)

use std::io;
use std::path::Path;

pub(crate) enum Storage {
    Owned(Vec<u8>),
    #[cfg(not(target_arch = "wasm32"))]
    Mapped(memmap2::Mmap),
}

impl Storage {
    pub(crate) fn bytes(&self) -> &[u8] {
        match self {
            Storage::Owned(v) => v,
            #[cfg(not(target_arch = "wasm32"))]
            Storage::Mapped(m) => m,
        }
    }

    /// ファイルを mmap する。触れたページだけが物理メモリに載る
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn map(path: &Path) -> io::Result<Self> {
        let file = std::fs::File::open(path)?;
        // SAFETY: 読み取り専用マップ。ファイルは開いている間は書き換えない前提
        // (書き換えられた場合も境界検査済みの読み出しなので UB にはならず、
        // 結果が壊れるだけ)。
        let map = unsafe { memmap2::Mmap::map(&file)? };
        Ok(Storage::Mapped(map))
    }

    /// mmap がない環境 (WASM) ではファイルを読み込む
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn map(path: &Path) -> io::Result<Self> {
        Ok(Storage::Owned(std::fs::read(path)?))
    }

    /// 読み出しがランダムアクセスなので先読みを抑える (madvise は unix のみ)
    pub(crate) fn advise_random(&self) {
        #[cfg(unix)]
        if let Storage::Mapped(m) = self {
            let _ = m.advise(memmap2::Advice::Random);
        }
    }
}
