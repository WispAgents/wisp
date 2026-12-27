//! An answer's pictures through the host (v1 routes/sessions.js `/sessions/:id/file`, `/reveal`): a picture in the
//! task's folder is found on disk, anything else is not, and Show in folder on a gone file says so.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{rig, rig_with, until};
use wisp_runtime::Recorder;
use wisp_runtime_api::commands::StartArgs;

/// A PNG's first bytes: enough for the content check on a file outside the folder.
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\x05\x0a\0\0\x0a\xec";

#[tokio::test(flavor = "multi_thread")]
async fn a_picture_in_the_tasks_folder_loads_and_nothing_outside_it_does_v1_media_host() {
    let r = rig().await;
    let dir = std::env::temp_dir().join(format!("wisp-media-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("shot.png"), b"png").unwrap();
    std::fs::write(dir.join("notes.txt"), b"txt").unwrap();
    let id =
        r.rt.create(StartArgs { prompt: "screenshot".into(), cwd: Some(dir.display().to_string()), hold: true, ..StartArgs::default() })
            .await
            .unwrap()
            .id
            .0;

    let f = r.rt.media(&id, "shot.png").await.unwrap().expect("in the folder");
    assert_eq!(f.path, dir.join("shot.png"));
    assert!(r.rt.media(&id, "notes.txt").await.unwrap().is_none(), "not a picture");
    assert!(r.rt.media(&id, "gone.png").await.unwrap().is_none(), "not on disk");
    assert!(r.rt.media(&id, "../../../etc/hosts.png").await.unwrap().is_none(), "outside, named by no block");
    let gone = r.rt.reveal(&id, "gone.png").await.unwrap_err();
    assert_eq!(gone.to_string(), "That file is gone.");
    // Show in folder names the file it opened on: a picture, or a doc block's markdown in the folder
    std::fs::write(dir.join("plan.md"), b"# plan").unwrap();
    assert_eq!(r.rt.reveal(&id, "shot.png").await.unwrap()["path"], dir.join("shot.png").display().to_string());
    assert_eq!(r.rt.reveal(&id, "plan.md").await.unwrap()["path"], dir.join("plan.md").display().to_string());
    std::fs::remove_dir_all(&dir).ok();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screenshot_in_tmp_is_copied_into_shots_and_still_shows_once_its_gone_v1_keep_images() {
    let tmp = std::env::temp_dir().join(format!("wisp-shots-{}", std::process::id()));
    let (home, work, shots) = (tmp.join("tmp"), tmp.join("work"), tmp.join("home/shots"));
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&work).unwrap();
    let shot = home.join("shot.png");
    std::fs::write(&shot, PNG).unwrap();
    let r = rig_with(Recorder { shots: Some(shots.clone()), ..Recorder::default() }).await;
    let id = r
        .rt
        .create(StartArgs { prompt: format!("shot {}", shot.display()), cwd: Some(work.display().to_string()), ..StartArgs::default() })
        .await
        .unwrap()
        .id
        .0;
    until("the turn to end", || async { r.rt.turns(&id, None, None).await.unwrap().last().is_some_and(|t| t.presentation.is_some()) })
        .await;
    let t = r.rt.turns(&id, None, None).await.unwrap().pop().unwrap();
    let block = t.presentation.unwrap().blocks.into_iter().find(|b| b["type"] == "image").expect("the picture");
    let copy = shots.join(&id).join(format!("{}-1.png", t.id.as_str()));
    assert_eq!(block["path"], copy.display().to_string());
    assert_eq!(block["source"], shot.display().to_string());
    assert_eq!(block["size"], serde_json::json!([1290, 2796]), "its place is known before it loads");
    assert_eq!(std::fs::read(&copy).unwrap(), PNG);
    // /tmp cleared: the page still gets the picture, by either path
    std::fs::remove_file(&shot).unwrap();
    assert_eq!(r.rt.media(&id, &shot.display().to_string()).await.unwrap().unwrap().path, copy);
    // the task deleted: its pictures go with it
    r.rt.delete(&id).await.unwrap();
    assert!(!shots.join(&id).exists());
    std::fs::remove_dir_all(&tmp).ok();
}

/// GET /api/sessions/:id/file: a path an answer block names outside the task's folder goes only when its bytes are
/// the picture or video its extension says. A key renamed `.png`, a `.png` link to a secret (outside, or one in the
/// folder pointing out) are never served; a real picture there is.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn a_file_a_block_names_outside_the_folder_is_served_only_when_its_bytes_are_a_picture_or_video() {
    let tmp = std::env::temp_dir().join(format!("wisp-media-out-{}", std::process::id()));
    let (work, out) = (tmp.join("work"), tmp.join("out"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    let secret = out.join("id_rsa");
    std::fs::write(&secret, b"-----BEGIN OPENSSH PRIVATE KEY-----\nb3BlbnNzaC1rZXk").unwrap();
    std::fs::write(out.join("real.png"), PNG).unwrap();
    std::fs::write(out.join("key.png"), b"-----BEGIN OPENSSH PRIVATE KEY-----").unwrap();
    std::fs::write(out.join("clip.mp4"), PNG).unwrap();
    std::os::unix::fs::symlink(&secret, out.join("link.png")).unwrap();
    std::os::unix::fs::symlink(&secret, work.join("inside.png")).unwrap();
    std::fs::write(work.join("own.png"), b"whatever the agent wrote").unwrap();
    let r = rig().await;
    let served = |name: &str| {
        let (rt, work, path) =
            (r.rt.clone(), work.clone(), if name.starts_with('/') { name.to_owned() } else { out.join(name).display().to_string() });
        async move {
            let id = rt
                .create(StartArgs { prompt: format!("shot {path}"), cwd: Some(work.display().to_string()), ..StartArgs::default() })
                .await
                .unwrap()
                .id
                .0;
            until("the answer", || async { rt.turns(&id, None, None).await.unwrap().last().is_some_and(|t| t.presentation.is_some()) })
                .await;
            rt.media(&id, &path).await.unwrap().map(|f| f.path)
        }
    };
    assert_eq!(served("real.png").await, Some(out.join("real.png")), "a real picture a block named");
    assert_eq!(served("key.png").await, None, "a key renamed .png");
    assert_eq!(served("link.png").await, None, "a .png link to a secret");
    assert_eq!(served("clip.mp4").await, None, "a picture named .mp4: the kinds must agree");
    assert_eq!(served("id_rsa").await, None, "no extension of ours");
    let inside = work.join("inside.png").display().to_string();
    assert_eq!(served(&inside).await, None, "a link in the folder that points out of it");
    // inside the folder, as v1: the extension is enough
    let own = work.join("own.png").display().to_string();
    assert_eq!(served(&own).await, Some(work.join("own.png")));
    std::fs::remove_dir_all(&tmp).ok();
}

/// Save to My Stuff (`Runtime::task_file`, v1 routes/stuff.js `taskFile`): a file in the task's folder or a picture
/// its answer showed goes; a file outside it, a link in the folder pointing out, or a doc block naming a key outside
/// the folder does not; a markdown doc it named outside does.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn save_to_my_stuff_copies_only_the_tasks_own_files_v1_task_file() {
    let tmp = std::env::temp_dir().join(format!("wisp-task-file-{}", std::process::id()));
    let (work, out) = (tmp.join("work"), tmp.join("out"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(work.join("math.js"), b"x").unwrap();
    std::fs::write(out.join("id_rsa"), b"-----BEGIN OPENSSH PRIVATE KEY-----").unwrap();
    std::fs::write(out.join("plan.md"), b"# plan").unwrap();
    std::os::unix::fs::symlink(out.join("id_rsa"), work.join("key.txt")).unwrap();
    let r = rig().await;
    let id =
        r.rt.create(StartArgs { prompt: "work".into(), cwd: Some(work.display().to_string()), hold: true, ..StartArgs::default() })
            .await
            .unwrap()
            .id
            .0;
    assert_eq!(r.rt.task_file(&id, "math.js").await.unwrap(), Some(work.join("math.js")));
    assert_eq!(r.rt.task_file(&id, "../out/id_rsa").await.unwrap(), None, "outside the folder");
    assert_eq!(r.rt.task_file(&id, "key.txt").await.unwrap(), None, "a link in the folder pointing out");
    assert_eq!(r.rt.task_file(&id, "gone.js").await.unwrap(), None);
    assert_eq!(r.rt.task_file(&id, "").await.unwrap(), None);
    assert!(r.rt.task_file("nope", "math.js").await.is_err(), "no such task");
    std::fs::remove_dir_all(&tmp).ok();
}

/// v1 `Store.keepDocs`: when a turn finishes, every `doc` block's file is snapshotted into the turn (`text`,
/// `abs`, and `truncated` past 512 KiB), including files in extra project dirs (`dirs`) and `.md` files outside
/// the folder; secrets (`.env`, outside non-doc files, and symlinks to secrets) are never snapshotted.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn doc_blocks_snapshot_existing_files_on_finish_and_refuse_secrets_v1_keep_docs() {
    let tmp = std::env::temp_dir().join(format!("wisp-keep-docs-{}", std::process::id()));
    let (work, extra, out) = (tmp.join("work"), tmp.join("extra"), tmp.join("out"));
    std::fs::create_dir_all(work.join("docs")).unwrap();
    std::fs::create_dir_all(&extra).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(work.join("docs/plan.md"), "# Plan\n\n- step 1\n").unwrap();
    std::fs::write(work.join(".env"), "API_KEY=secret\n").unwrap();
    std::fs::write(work.join("big.md"), "x".repeat(600 * 1024)).unwrap();
    std::fs::write(extra.join("notes.md"), "# Extra\n").unwrap();
    std::fs::write(out.join("report.md"), "# Outside report\n").unwrap();
    let secret = out.join("id_rsa");
    std::fs::write(&secret, "-----BEGIN OPENSSH PRIVATE KEY-----\n").unwrap();
    std::os::unix::fs::symlink(&secret, out.join("link.md")).unwrap();
    std::os::unix::fs::symlink(&secret, work.join("inside-link.md")).unwrap();

    let r = rig().await;
    let run_doc = |path: String, dirs: Vec<String>| {
        let (rt, work) = (r.rt.clone(), work.clone());
        async move {
            let id = rt
                .create(StartArgs { prompt: format!("doc {path}"), cwd: Some(work.display().to_string()), dirs, ..StartArgs::default() })
                .await
                .unwrap()
                .id
                .0;
            until("turn presentation", || async {
                rt.turns(&id, None, None).await.unwrap().last().is_some_and(|t| t.presentation.is_some())
            })
            .await;
            let t = rt.turns(&id, None, None).await.unwrap().pop().unwrap();
            t.presentation.unwrap().blocks.into_iter().find(|b| b["type"] == "doc").expect("doc block")
        }
    };

    // relative path in cwd: snapshotted with text and abs, and survives file deletion
    let kept = run_doc("docs/plan.md".into(), vec![]).await;
    assert_eq!(kept["text"], "# Plan\n\n- step 1\n");
    assert_eq!(kept["abs"], work.join("docs/plan.md").display().to_string());
    assert!(kept.get("truncated").is_none());

    // extra project dir: resolved and snapshotted
    let from_extra = run_doc("notes.md".into(), vec![extra.display().to_string()]).await;
    assert_eq!(from_extra["text"], "# Extra\n");
    assert_eq!(from_extra["abs"], extra.join("notes.md").display().to_string());

    // outside .md file: allowed and snapshotted
    let outside = run_doc(out.join("report.md").display().to_string(), vec![]).await;
    assert_eq!(outside["text"], "# Outside report\n");

    // large doc: truncated at 512 KiB
    let big = run_doc("big.md".into(), vec![]).await;
    assert_eq!(big["text"].as_str().unwrap().len(), 512 * 1024);
    assert_eq!(big["truncated"], true);

    // missing file: no text snapshotted
    let missing = run_doc("docs/missing.md".into(), vec![]).await;
    assert!(missing.get("text").is_none());

    // security: .env, outside non-doc, and symlinks to secrets are never snapshotted
    for bad in [".env".to_owned(), secret.display().to_string(), out.join("link.md").display().to_string(), "inside-link.md".to_owned()] {
        let b = run_doc(bad.clone(), vec![]).await;
        assert!(b.get("text").is_none(), "must not snapshot {bad}: {b}");
    }

    std::fs::remove_dir_all(&tmp).ok();
}

/// Blocks shown before their turn ends (a call's screen, ADR-0272): a walk's lines are read into it from the task's own folders
/// alone, a before and after's pictures are copied, and what can't be read is said rather than shown empty.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn blocks_shown_early_have_their_lines_and_pictures_and_nothing_from_outside() {
    let tmp = std::env::temp_dir().join(format!("wisp-ready-{}", std::process::id()));
    let (work, out) = (tmp.join("work"), tmp.join("out"));
    std::fs::create_dir_all(&work).unwrap();
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(work.join("a.ts"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(work.join(".env"), "API_KEY=secret\n").unwrap();
    std::fs::write(out.join("key.ts"), "secret\n").unwrap();
    std::os::unix::fs::symlink(out.join("key.ts"), work.join("link.ts")).unwrap();
    for n in ["before.png", "after.png"] {
        std::fs::write(work.join(n), PNG).unwrap();
    }
    let r = rig_with(Recorder { shots: Some(tmp.join("shots")), ..Recorder::default() }).await;
    let args = StartArgs { prompt: "x".into(), cwd: Some(work.display().to_string()), ..StartArgs::default() };
    let id = r.rt.create(args).await.unwrap().id.0;
    let walk = |file: &str| vec![serde_json::json!({ "type": "walk", "stops": [{ "file": file, "lines": 1, "say": "Here." }] })];

    let ready = r.rt.ready_blocks(&id, walk("a.ts")).await.unwrap();
    assert_eq!(ready[0]["stops"][0]["code"], "one\ntwo\nthree");
    for f in [".env", "link.ts", "gone.ts", "../out/key.ts"] {
        let why = r.rt.ready_blocks(&id, walk(f)).await.unwrap_err().to_string();
        assert!(why.contains("Stop 1") && !why.contains("secret"), "{f}: {why}");
    }

    let two = serde_json::json!({ "type": "compare", "before": { "path": "before.png" }, "after": { "path": "after.png" } });
    let ready = r.rt.ready_blocks(&id, vec![two]).await.unwrap();
    std::fs::remove_file(work.join("before.png")).unwrap();
    let kept = ready[0]["before"]["path"].as_str().unwrap();
    assert!(std::path::Path::new(kept).is_file() && kept != ready[0]["after"]["path"].as_str().unwrap(), "{kept}");
    std::fs::remove_dir_all(&tmp).ok();
}
