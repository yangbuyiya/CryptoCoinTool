//! Versioned sidecars. Never replace an unreadable or newer file.
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};

pub struct Files {
    path: Mutex<PathBuf>,
}
impl Files {
    pub fn new(settings: &Path) -> Self {
        Self {
            path: Mutex::new(settings.to_owned()),
        }
    }
    fn access(&self, kind: &str, data: Option<Value>) -> Result<Value, String> {
        let path = self.path.lock().map_err(|_| "本地文件正忙")?;
        let file = path.with_file_name(match kind {
            "indicators" => "chart-indicators.json",
            "drawings" => "chart-drawings.json",
            "derivatives" => "chart-derivatives.json",
            _ => return Err("未知图表文件".into()),
        });
        let old = read(&file)?;
        if let Some(value) = data {
            if !value.is_object() || value.to_string().len() > 1_048_576 {
                return Err("图表配置格式或大小无效".into());
            }
            save(&file, &value)?;
            Ok(value)
        } else {
            Ok(old.unwrap_or_else(|| json!({})))
        }
    }
}

pub fn read(path: &Path) -> Result<Option<Value>, String> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("读取失败 {e}")),
    };
    let file: Value = serde_json::from_slice(&bytes).map_err(|_| "文件损坏，已保留原件")?;
    if file["version"] != 1 || !file["data"].is_object() {
        return Err("文件版本或格式不兼容，已保留原件".into());
    }
    Ok(Some(file["data"].clone()))
}
pub fn save(path: &Path, data: &Value) -> Result<(), String> {
    let parent = path.parent().ok_or("无法定位配置目录")?;
    let write = || -> std::io::Result<()> {
        fs::create_dir_all(parent)?;
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        serde_json::to_writer(&mut temp, &json!({"version":1,"data":data}))?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        temp.persist(path)?;
        Ok(())
    };
    write().map_err(|e| format!("写入失败，保留上次保存的配置 {e}"))
}

#[tauri::command]
pub fn chart_file(
    files: tauri::State<'_, Files>,
    kind: String,
    data: Option<Value>,
) -> Result<Value, String> {
    files.access(&kind, data)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn public_tools_have_a_separate_versioned_file() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::new(&dir.path().join("settings.json"));
        let data = json!({"hover":false,"heatmap":{"on":true}});
        files.access("derivatives", Some(data.clone())).unwrap();
        assert_eq!(files.access("derivatives", None).unwrap(), data);
        assert_eq!(files.access("indicators", None).unwrap(), json!({}));
        assert_eq!(files.access("drawings", None).unwrap(), json!({}));
        let file = dir.path().join("chart-derivatives.json");
        fs::write(&file, r#"{"version":2,"data":{}}"#).unwrap();
        assert!(files.access("derivatives", Some(json!({}))).is_err());
        assert_eq!(fs::read_to_string(file).unwrap(), r#"{"version":2,"data":{}}"#);
    }
    #[test]
    fn independent_files_leave_all_settings_and_future_formats_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("settings.json");
        for v in 1..=4 {
            let existing = format!("{{\"version\":{v}}}");
            fs::write(&file, &existing).unwrap();
            Files::new(&file)
                .access("indicators", Some(json!({"v":v})))
                .unwrap();
            assert_eq!(
                Files::new(&file).access("indicators", None).unwrap()["v"],
                v
            );
            assert_eq!(fs::read_to_string(&file).unwrap(), existing);
        }
        let files = Files::new(&file);
        let path = file.with_file_name("chart-drawings.json");
        for bad in ["bad", r#"{"version":2,"data":{}}"#] {
            fs::write(&path, bad).unwrap();
            assert!(files.access("drawings", Some(json!({}))).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), bad);
        }
        assert!(files.access("../settings", Some(json!({}))).is_err());
        assert!(files.access("indicators", None).is_ok());
        assert!(save(&file.join("bad"), &json!({})).is_err());
    }
}
