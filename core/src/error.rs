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
    #[error("這台電腦還讀不了這種圖，要先裝 HEIF 或 AV1 擴充")]
    Codec,
    #[error("圖片太大")]
    TooBig,
    #[error("這段影片讀不了，可能壞了，或是 macOS 不支援它的格式")]
    Film,
    #[error("找不到檔案：{0}")]
    Missing(PathBuf),
    #[error("系統沒有說這個螢幕原本的桌布是什麼，換不回去")]
    Original,
    #[error("找不到這個項目：{0}")]
    NotFound(String),
    #[error("合輯裡沒有可以掛的圖")]
    Empty,
    #[error("這個螢幕正在試看，結束後才能換")]
    Trying,
    #[error("系統拒絕換桌布：{0}")]
    Desktop(String),
    #[error("丟不進垃圾桶：{0}")]
    Trash(String),
    #[error("原來的位置已經有別的檔案：{0}")]
    Taken(PathBuf),
    #[error("這不是原本那張圖：{0}")]
    Other(PathBuf),
    #[error("已經在圖庫裡了：{0}")]
    Listed(PathBuf),
    #[error("沒辦法改登入時啟動：{0}")]
    Login(String),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Error::Db(_) => "db",
            Error::Io { .. } => "io",
            Error::Unsupported => "unsupported",
            Error::Broken => "broken",
            Error::Codec => "codec",
            Error::TooBig => "too-big",
            Error::Film => "film",
            Error::Missing(_) => "missing",
            Error::Original => "original",
            Error::NotFound(_) => "not-found",
            Error::Empty => "empty",
            Error::Trying => "trying",
            Error::Desktop(_) => "desktop",
            Error::Trash(_) => "trash",
            Error::Taken(_) => "taken",
            Error::Other(_) => "other",
            Error::Listed(_) => "listed",
            Error::Login(_) => "login",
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
