use winreg::enums::HKEY_CURRENT_USER;
use winreg::RegKey;

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE_NAME: &str = "Translune";

pub fn apply(enable: bool, hidden: bool) -> Result<(), String> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(RUN_KEY).map_err(|e| format!("无法访问开机启动项：{e}"))?;
    if enable {
        let exe = std::env::current_exe().map_err(|e| format!("无法获取程序路径：{e}"))?;
        let mut cmd = format!("\"{}\"", exe.display());
        if hidden {
            cmd.push_str(" --hidden");
        }
        key.set_value(VALUE_NAME, &cmd).map_err(|e| format!("无法写入开机启动项：{e}"))?;
    } else {
        let _ = key.delete_value(VALUE_NAME);
    }
    Ok(())
}
