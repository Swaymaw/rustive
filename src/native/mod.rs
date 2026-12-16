//! Generic native-session routing. Users can select this in Lab without
//! modifying a notebook or enabling a Workbench Cargo feature.
pub(crate) mod worker;

fn marker_value(source: &str) -> Option<&str> {
    let line = source.trim_start().lines().next()?;
    line.strip_prefix("// workbench:").map(str::trim)
}

pub(crate) fn marker(source: &str) -> bool {
    marker_value(source)
        .is_some_and(|m| m == "native" || m.split_whitespace().next() == Some("candle"))
}

pub(crate) fn validate_marker(source: &str) -> Result<(), String> {
    let mut parts = marker_value(source).unwrap_or("").split_whitespace();
    if parts.next() == Some("candle") && parts.any(|p| p != "cpu") {
        return Err("The old Candle device marker does not select a device in Native Rust. Use // workbench: native and select the device in the Rust code and Cargo manifest.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_gpu_markers_fail_closed() {
        assert!(marker("// workbench: candle metal:0\nfn main() {}"));
        assert!(validate_marker("// workbench: candle metal:0\nfn main() {}").is_err());
        assert!(validate_marker("// workbench: candle cpu\nfn main() {}").is_ok());
        assert!(validate_marker("// workbench: native\nfn main() {}").is_ok());
    }
}
