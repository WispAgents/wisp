//! The variable names a user may give a sandbox (Settings → Sandboxes → Env, `sandbox.env`), the grid's and the
//! user's own destinations alike. wisp's own, the loader's and the clouds' metadata variables are refused: a value
//! set there could redirect a box's wisp, inject a library, or point a cloud SDK at another account's credentials.

/// `Ok` for a name the user may set; else why not, said for the user.
pub fn env_key_ok(k: &str) -> Result<(), String> {
    let mut b = k.bytes();
    let shaped = k.len() <= 64
        && b.next().is_some_and(|c| c.is_ascii_alphabetic() || c == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_');
    if !shaped {
        return Err("A name like DATABASE_URL: letters, digits and _, not starting with a digit.".into());
    }
    let reserved = ["WISP_", "LD_", "DYLD_", "K_", "AWS_CONTAINER_"].iter().any(|p| k.starts_with(p))
        || ["CLAUDE_CODE_OAUTH_TOKEN", "PATH", "HOME", "USER", "SHELL", "NODE_OPTIONS", "HOSTNAME", "PORT"].contains(&k);
    if reserved {
        return Err(format!("{k} is wisp's own: pick another name."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wisps_loaders_and_clouds_names_are_refused() {
        for ok in ["DATABASE_URL", "_X", "ANTHROPIC_API_KEY", "a1"] {
            assert_eq!(env_key_ok(ok), Ok(()), "{ok}");
        }
        for bad in ["WISP_HOME", "LD_PRELOAD", "DYLD_INSERT_LIBRARIES", "K_SERVICE", "AWS_CONTAINER_CREDENTIALS_FULL_URI", "PORT", "PATH"] {
            assert!(env_key_ok(bad).unwrap_err().contains("wisp's own"), "{bad}");
        }
        for bad in ["", "1X", "A-B", &"A".repeat(65)] {
            assert!(env_key_ok(bad).unwrap_err().starts_with("A name like"), "{bad}");
        }
    }
}
