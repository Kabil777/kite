use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

pub struct PluginWorkerClient {
    pub plugin_id: String,
    pub package_dir: PathBuf,
    process: Child,
    stdin: ChildStdin,
    reader: BufReader<ChildStdout>,
    req_id: u64,
}

impl PluginWorkerClient {
    pub fn spawn(plugin_id: &str, package_dir: &Path, config: Option<&Value>) -> Result<Self, String> {
        let venv_python = Path::new("/home/kabil/.local/share/kite/.venv/bin/python3");
        let python_bin = if venv_python.exists() {
            venv_python
        } else {
            Path::new("python3")
        };

        let canonical_dir = package_dir.canonicalize().unwrap_or_else(|_| package_dir.to_path_buf());

        let mut child = Command::new(python_bin)
            .args([
                "-m",
                "main.plugin_worker",
                "--worker",
                "--package",
                &canonical_dir.to_string_lossy(),
            ])
            .current_dir("/home/kabil/.local/share/kite")
            .env("PYTHONPATH", "/home/kabil/.local/share/kite")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .map_err(|e| format!("Failed to spawn plugin worker: {}", e))?;

        let stdin = child.stdin.take().ok_or("Failed to open child stdin")?;
        let stdout = child.stdout.take().ok_or("Failed to open child stdout")?;
        let reader = BufReader::new(stdout);

        let mut client = Self {
            plugin_id: plugin_id.to_string(),
            package_dir: canonical_dir.clone(),
            process: child,
            stdin,
            reader,
            req_id: 0,
        };

        // Send initialize
        let mut env_map = HashMap::new();
        for (k, v) in std::env::vars() {
            if !k.contains('\0') && !v.contains('\0') && !k.contains('=') {
                env_map.insert(k, v);
            }
        }

        let default_cfg = json!({});
        let cfg_val = config.unwrap_or(&default_cfg);

        let init_params = json!({
            "api_version": 2,
            "wire_version": 1,
            "plugin_id": plugin_id,
            "directory": canonical_dir.to_string_lossy(),
            "config": cfg_val,
            "environment": env_map
        });

        let resp = client.call_method("initialize", init_params)?;
        if resp.get("error").is_some() {
            return Err(format!("Plugin initialize error: {:?}", resp["error"]));
        }

        Ok(client)
    }

    fn call_method(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.req_id += 1;
        let id = self.req_id;

        let req = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });

        let mut req_str = serde_json::to_string(&req).map_err(|e| e.to_string())?;
        req_str.push('\n');

        self.stdin
            .write_all(req_str.as_bytes())
            .map_err(|e| format!("Failed to write to worker: {}", e))?;
        self.stdin
            .flush()
            .map_err(|e| format!("Failed to flush to worker: {}", e))?;

        let mut line = String::new();
        self.reader
            .read_line(&mut line)
            .map_err(|e| format!("Failed to read worker response: {}", e))?;

        if line.trim().is_empty() {
            return Err("Worker returned empty response".to_string());
        }

        let resp: Value = serde_json::from_str(&line).map_err(|e| format!("Invalid JSON from worker: {}", e))?;
        Ok(resp)
    }

    pub fn search(&mut self, query: &str) -> Result<Value, String> {
        let params = json!({ "query": query });
        let resp = self.call_method("search", params)?;
        if let Some(err) = resp.get("error") {
            return Err(format!("Worker search error: {:?}", err));
        }
        Ok(resp.get("result").cloned().unwrap_or(json!({})))
    }

    pub fn handle_event(&mut self, event: &Value) -> Result<Value, String> {
        let params = json!({ "event": event });
        let resp = self.call_method("handle_event", params)?;
        if let Some(err) = resp.get("error") {
            return Err(format!("Worker handle_event error: {:?}", err));
        }
        Ok(resp.get("result").cloned().unwrap_or(json!({})))
    }

    pub fn shutdown(&mut self) {
        let req = json!({
            "jsonrpc": "2.0",
            "method": "shutdown"
        });
        if let Ok(mut req_str) = serde_json::to_string(&req) {
            req_str.push('\n');
            let _ = self.stdin.write_all(req_str.as_bytes());
            let _ = self.stdin.flush();
        }
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

impl Drop for PluginWorkerClient {
    fn drop(&mut self) {
        self.shutdown();
    }
}
