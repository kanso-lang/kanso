//! The library's reference page is written from the comments in lib/ each time
//! the site is built (kanso#2658), so a public name with no comment is a name
//! the page cannot explain. `scripts/library_page` refuses one, and this is
//! where a change that adds one goes red.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// A directory with an empty docs/ to write the page in.
fn staged(name: &str) -> PathBuf {
    let stage = std::env::temp_dir().join(format!("kanso-library-page-{name}"));
    let _ = std::fs::remove_dir_all(&stage);
    std::fs::create_dir_all(stage.join("docs")).expect("a directory to stage in");
    stage
}

fn written(stage: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_kanso"))
        .arg("run")
        .arg(repo().join("scripts/library_page"))
        .current_dir(stage)
        .output()
        .expect("kanso runs")
}

fn page(stage: &Path) -> String {
    std::fs::read_to_string(stage.join("docs/library.html")).expect("the page was written")
}

#[cfg(unix)]
#[test]
fn every_module_and_name_in_the_library_has_a_comment() {
    let stage = staged("whole");
    std::os::unix::fs::symlink(repo().join("lib"), stage.join("lib")).expect("lib links");
    let done = written(&stage);
    let said = String::from_utf8_lossy(&done.stderr);
    assert!(done.status.success(), "{said}");
    let page = page(&stage);
    for module in kanso::SHIPPED_MODULES {
        assert!(page.contains(&format!("<h2 id=\"{module}\">")), "{module} is not on the page");
    }
}

const TOLD: &str = "# Counting sheep.

import \"std/list\"

# A sheep, and where it stands.
pub type sheep
  name
  field

# How many there are. Below 1 there are `none`:
#
#     flock/tally [a b] > 1
#
# and `&` is a character a page has to spell.
pub fn tally []
  none

pub fn tally flock
  list/count flock (_ -> true)
";

#[test]
fn a_name_is_shown_with_its_parameters_its_fields_and_its_comment() {
    let stage = staged("told");
    std::fs::create_dir_all(stage.join("lib/flock")).expect("a module");
    std::fs::write(stage.join("lib/flock/flock.kso"), TOLD).expect("it writes");
    let done = written(&stage);
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let page = page(&stage);
    let shown = page.split_once("</nav>\n\n").expect("a page of modules").1;
    let want = "<h2 id=\"std/flock\"><code>std/flock</code></h2>
<p>Counting sheep.</p>
<dl>
<dt id=\"std/flock/tally\"><code>tally flock</code></dt>
<dd><p>How many there are. Below 1 there are <code>none</code>:</p>
<pre><code>flock/tally [a b] &gt; 1</code></pre>
<p>and <code>&amp;</code> is a character a page has to spell.</p></dd>
<dt id=\"std/flock/sheep\"><code>type sheep
  name
  field</code></dt>
<dd><p>A sheep, and where it stands.</p></dd>
</dl>

</article>
";
    assert_eq!(shown, want);
}

#[test]
fn a_name_with_no_comment_is_named_and_refused() {
    let stage = staged("untold");
    std::fs::create_dir_all(stage.join("lib/flock")).expect("a module");
    let bare =
        TOLD.replace("# Counting sheep.\n\n", "").replace("# A sheep, and where it stands.\n", "");
    std::fs::write(stage.join("lib/flock/flock.kso"), bare).expect("it writes");
    let done = written(&stage);
    assert_eq!(done.status.code(), Some(1));
    assert_eq!(
        String::from_utf8_lossy(&done.stderr),
        "std/flock: the module has no comment\nstd/flock: sheep has no comment\n"
    );
    assert!(!stage.join("docs/library.html").exists());
}
