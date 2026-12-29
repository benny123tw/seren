use std::path::PathBuf;

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("資料庫：{0}")]
    Db(#[from] rusqlite::Error),
    #[error("{path}：{source}")]
    Io { path: PathBuf, source: std::io::Error },
    #[error("不支援的圖片格式")]
    Unsupported,
    #[error("圖片壞了或不完整")]
    Broken,
    /// 圖沒有壞，是 Windows 少了讀它的元件。
    #[error("這台電腦還讀不了這種圖，要先裝 HEIF 或 AV1 擴充")]
    Codec,
    #[error("圖片太大")]
    TooBig,
    #[error("找不到檔案：{0}")]
    Missing(PathBuf),
    #[error("找不到這個項目：{0}")]
    NotFound(String),
    #[error("合輯裡沒有可以掛的圖")]
    Empty,
    #[error("系統拒絕換桌布：{0}")]
    Desktop(String),
    /// 沒有刪掉，檔案還在原處。例如網路磁碟沒有垃圾桶。
    #[error("丟不進垃圾桶：{0}")]
    Trash(String),
    #[error("原來的位置已經有別的檔案：{0}")]
    Taken(PathBuf),
}

impl Error {
    /// 給介面判斷用的固定代碼，不隨文字改變。
    pub fn code(&self) -> &'static str {
        match self {
            Error::Db(_) => "db",
            Error::Io { .. } => "io",
            Error::Unsupported => "unsupported",
            Error::Broken => "broken",
            Error::Codec => "codec",
            Error::TooBig => "too-big",
            Error::Missing(_) => "missing",
            Error::NotFound(_) => "not-found",
            Error::Empty => "empty",
            Error::Desktop(_) => "desktop",
            Error::Trash(_) => "trash",
            Error::Taken(_) => "taken",
        }
    }
}

pub(crate) trait At<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T>;
}
impl<T> At<T> for std::io::Result<T> {
    fn at(self, path: impl Into<PathBuf>) -> Result<T> {
        self.map_err(|source| Error::Io { path: path.into(), source })
    }
}
