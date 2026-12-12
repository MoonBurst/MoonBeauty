//! Freeze-frame capture via grim.

pub fn capture_output(name: Option<&str>) -> Result<Vec<u8>, String> {
    // Resolved the same way the bar cover and the amogus scan resolve it, so a
    // systemd unit with a thinner PATH still finds a system-profile grim.
    let grim = crate::libraries::process::find_bin("grim", &["/run/current-system/sw/bin/grim"])
        .ok_or("grim not found in PATH or /run/current-system/sw/bin")?;
    let mut cmd = std::process::Command::new(grim);
    if let Some(n) = name {
        cmd.args(["-o", n]);
    }
    cmd.arg("-");
    let output = cmd.output().map_err(|e| format!("grim spawn: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr);
        return Err(format!("grim failed: {}", err.trim()));
    }
    Ok(output.stdout)
}
