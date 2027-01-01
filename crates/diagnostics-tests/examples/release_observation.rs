//! Release acceptance for chrono-diagnostics.
#![allow(unexpected_cfgs)]
#[cfg(not(verus_keep_ghost))]
use chrono_diagnostics::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

verus! {
pub(crate) fn build_request(first: Option<&str>, remaining: usize) -> (ok: bool)
    ensures ok == (remaining == 0 && match first {
        Some(flag) => flag@ == "--build"@,
        None => false,
    }),
{
    match first {
        Some(flag) => remaining == 0 && str::eq(flag, "--build"),
        None => false,
    }
}

fn decimal(field:&[u8])->(ok:bool)
    ensures ok == (field.len()>0 && forall |i:int| 0 <= i < field.len() ==> 48 <= #[trigger] field@[i] <= 57),
{
    if field.len()==0 {return false;}
    let mut i=0;
    while i < field.len()
        invariant i <= field.len(), forall |j:int| 0 <= j < i ==> 48 <= #[trigger] field@[j] <= 57,
        decreases field.len()-i,
    {
        if field[i]<48 || field[i]>57 {return false;}
        i+=1;
    }
    true
}
fn expired(code: i32, reply: &String) -> (ok: bool)
    ensures ok == (code == 0 && reply@ == "null"@),
{
    code == 0 && *reply == "null".to_string()
}
}

#[cfg(not(verus_keep_ghost))]
mod native {
    use super::*;
    use std::{
        env, fs,
        io::Write,
        path::{Path, PathBuf},
        process::Command,
    };
    type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
    type Run<'a> = dyn FnMut(&mut Command) -> Result<(i32, Vec<u8>, Vec<u8>)> + 'a;

    fn version(line: &str) -> bool {
        let Some(version) = line.strip_prefix("chrono-diagnostics ") else {
            return false;
        };
        let mut fields = version.split('.');
        (0..3).all(|_| fields.next().is_some_and(|field| decimal(field.as_bytes())))
            && fields.next().is_none()
    }

    fn exercise(binary: &Path, temp: &Path, run: &mut Run<'_>) -> Result<()> {
        let (code, out, err) = run(Command::new(binary).arg("--version"))?;
        std::io::stderr().write_all(&err)?;
        let mut found = false;
        for line in String::from_utf8_lossy(&out)
            .split('\n')
            .filter(|s| version(s))
        {
            found = true;
            println!("{line}");
        }
        if !found || code != 0 {
            return Err("unexpected diagnostics version".into());
        }
        let (code, out, err) = run(Command::new(binary).arg("expire-logs-v1").arg(temp))?;
        std::io::stderr().write_all(&err)?;
        if !expired(
            code,
            &std::str::from_utf8(&out)?
                .trim_end_matches('\n')
                .to_string(),
        ) {
            return Err("unexpected expiration result".into());
        }
        Ok(())
    }

    pub fn build() -> Result<()> {
        let mut args = env::args().skip(1);
        let first = args.next();
        if !build_request(first.as_deref(), args.len()) {
            return Err("expected --build".into());
        }
        let temp = PathBuf::from(env::var("RUNNER_TEMP")?);
        let binary =
            PathBuf::from(env::var("CARGO_TARGET_DIR")?).join("release/chrono-diagnostics");
        exercise(&binary, &temp, &mut |cmd| {
            let out = cmd.output()?;
            Ok((
                out.status.code().ok_or("child terminated by signal")?,
                out.stdout,
                out.stderr,
            ))
        })?;
        let dist = temp.join("dist");
        fs::create_dir(&dist)?;
        fs::copy(
            binary,
            dist.join(format!("chrono-diagnostics-{}", env::var("PLATFORM")?)),
        )?;
        Ok(())
    }

    #[test]
    fn exact_versions_and_cleanup() {
        for v in ["1.2.3", "001.0.10"] {
            assert!(version(&format!("chrono-diagnostics {v}")));
        }
        for v in ["1", "1..3", "1.2.3-rc", "1.2.3.4", "1.2.+3", "1.2.3\r"] {
            assert!(!version(&format!("chrono-diagnostics {v}")));
        }
        for (code, output, wanted) in [
            (0, "null\n", true),
            (2, "null\n", false),
            (0, "null\n\n", true),
            (0, "null ", false),
            (0, "true", false),
        ] {
            let mut calls = 0;
            let result = exercise(Path::new("/program"), Path::new("/logs"), &mut |cmd| {
                calls += 1;
                assert_eq!(cmd.get_program(), "/program");
                if calls == 1 {
                    assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["--version"]);
                    Ok((0, b"chrono-diagnostics 1.2.3\n".to_vec(), vec![]))
                } else {
                    assert_eq!(
                        cmd.get_args().collect::<Vec<_>>(),
                        ["expire-logs-v1", "/logs"]
                    );
                    Ok((code, output.as_bytes().to_vec(), vec![]))
                }
            });
            assert_eq!(calls, 2);
            assert_eq!(result.is_ok(), wanted);
        }
    }
}

#[cfg(not(verus_keep_ghost))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    native::build()
}
