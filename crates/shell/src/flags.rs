//! The shell's own command-line flags, read from what the kit's [`DevFlags`] left over;
//! whatever the shell does not know is the app's (see [`crate::app_args`]).
//!
//! - `--minimized`: start in the tray.
//! - `--route <dest|settings|settings/<id>>`: open on that page.
//! - `--control`: tray steps on stdin, for measurements (see [`crate::control`]).
//! - `--update-endpoint <url>`: test windows only; check that manifest at once.
//!
//! [`DevFlags`]: veelume_kit::dev::DevFlags

use crate::Route;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShellFlags {
    pub minimized: bool,
    pub control: bool,
    pub route: Option<Route>,
    pub update_endpoint: Option<String>,
    /// Everything else, in order, for the app.
    pub app: Vec<String>,
}

impl ShellFlags {
    pub fn parse(rest: &[String]) -> Self {
        let mut flags = Self::default();
        let mut args = rest.iter();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--minimized" => flags.minimized = true,
                "--control" => flags.control = true,
                "--route" => {
                    let value = args.next().map(String::as_str).unwrap_or_default();
                    flags.route = Route::parse(value);
                    if flags.route.is_none() {
                        tracing::warn!(route = value, "--route: not a route; ignored");
                    }
                }
                "--update-endpoint" => flags.update_endpoint = args.next().cloned(),
                _ => flags.app.push(arg.clone()),
            }
        }
        flags
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(line: &str) -> ShellFlags {
        ShellFlags::parse(
            &line
                .split_whitespace()
                .map(str::to_string)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn shell_flags_are_taken_and_the_rest_left_to_the_app() {
        let flags = parse("--profile x --route settings/desktop --minimized --verbose");
        assert!(flags.minimized && !flags.control);
        assert_eq!(flags.route, Some(Route::settings("desktop")));
        assert_eq!(flags.app, ["--profile", "x", "--verbose"]);
    }

    #[test]
    fn a_bad_route_is_ignored() {
        assert_eq!(parse("--route a/b/c").route, None);
        assert_eq!(parse("--route").route, None);
    }
}
