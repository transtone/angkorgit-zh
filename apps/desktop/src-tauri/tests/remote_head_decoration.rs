use angkorgit_lib::test_api::{history, HistoryQuery};
use git2::{Repository, Signature};
use std::path::PathBuf;

struct Fixture {
    dir: PathBuf,
    local: Repository,
}

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "angkorgit-remote-head-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let remote = Repository::init_bare(dir.join("remote.git")).unwrap();
        let tree_oid = remote.treebuilder(None).unwrap().write().unwrap();
        let tree = remote.find_tree(tree_oid).unwrap();
        let sig = Signature::now("Test", "test@example.com").unwrap();
        remote
            .commit(Some("refs/heads/main"), &sig, &sig, "initial", &tree, &[])
            .unwrap();
        drop(tree);
        remote.set_head("refs/heads/main").unwrap();
        let local = Repository::init(dir.join("local")).unwrap();
        local
            .remote("origin", remote.path().to_str().unwrap())
            .unwrap()
            .fetch(&[] as &[&str], None, None)
            .unwrap();
        local
            .reference_symbolic(
                "refs/remotes/origin/HEAD",
                "refs/remotes/origin/main",
                true,
                "fixture",
            )
            .unwrap();
        Self { dir, local }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn remote_head_is_not_rendered_as_a_ref() {
    let fixture = Fixture::new();
    let path = fixture.dir.join("local");
    let page = history(
        path.to_str().unwrap(),
        HistoryQuery {
            skip: 0,
            limit: 50,
            search: None,
            author: None,
            branch: None,
        },
    )
    .unwrap();

    let refs: Vec<&str> = page
        .commits
        .iter()
        .flat_map(|commit| commit.refs.iter())
        .map(|info| info.shorthand.as_str())
        .collect();
    assert!(
        refs.iter().all(|name| !name.ends_with("/HEAD")),
        "origin/HEAD 不应作为引用出现：{refs:?}"
    );
    assert!(
        refs.iter().any(|name| *name == "origin/main"),
        "远端跟踪分支仍需显示：{refs:?}"
    );
    assert!(
        fixture
            .local
            .find_reference("refs/remotes/origin/HEAD")
            .is_ok(),
        "夹具必须保留符号引用，测试才有效"
    );
}
