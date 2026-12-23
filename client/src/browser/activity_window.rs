//! An activity runs in a window of its own with no way into ours (trap 35). A page
//! cannot make one; how a browser isolates an activity is not designed (#731).

use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

pub struct BundleFile {
    pub mime: String,
    pub bytes: Arc<[u8]>,
}

pub struct Bundle {
    pub files: HashMap<String, BundleFile>,
}

impl Bundle {
    pub fn single_page(html: &str) -> Self {
        let mut files = HashMap::new();
        files.insert(
            "index.html".to_string(),
            BundleFile {
                mime: "text/html; charset=utf-8".into(),
                bytes: Arc::from(html.as_bytes()),
            },
        );
        Bundle { files }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum FromActivity {
    Call {
        id: u64,
        method: String,
        params: Value,
    },
    Closed,
    Failed(String),
}

pub struct OpenSpec {
    pub key: u64,
    pub title: String,
    pub host: String,
    pub bundle: Arc<Bundle>,
    pub tx: UnboundedSender<FromActivity>,
}

pub fn open(spec: OpenSpec) {
    let _ = spec.tx.send(FromActivity::Failed(
        "Activities are not available in the browser yet.".into(),
    ));
}

pub fn close(_key: u64) {}

pub fn is_open(_key: u64) -> bool {
    false
}

pub fn focus(_key: u64) {}

pub fn reply(_key: u64, _id: u64, _result: Result<Value, String>) {}

pub fn emit(_key: u64, _event: &str, _data: &Value) {}
