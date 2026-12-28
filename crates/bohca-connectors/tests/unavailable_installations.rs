use anyhow::Result;
use bohca_connectors::{Connector, Epic, Steam};
use std::sync::atomic::AtomicBool;

#[test]
fn manifest_with_unavailable_installation_is_never_an_authoritative_empty_scan() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path();
    std::fs::create_dir_all(root.join("steamapps"))?;
    std::fs::write(
        root.join("steamapps/appmanifest_10.acf"),
        r#""AppState" { "appid" "10" "name" "Missing drive example" "installdir" "Unavailable" "StateFlags" "4" }"#,
    )?;
    let cancel = AtomicBool::new(false);
    let steam = Steam {
        roots: vec![root.into()],
    }
    .discover(&cancel)?;
    assert!(!steam.complete);
    assert!(!steam.warnings.is_empty());
    std::fs::write(
        root.join("test.item"),
        serde_json::to_vec(
            &serde_json::json!({"AppName":"Example","DisplayName":"Example","InstallLocation":root.join("unavailable-epic"),"LaunchExecutable":"Game.exe"}),
        )?,
    )?;
    let epic = Epic {
        manifests: root.into(),
        launcher: None,
    }
    .discover(&cancel)?;
    assert!(!epic.complete);
    assert_eq!(epic.games.len(), 1);
    assert!(epic.games[0].install_path.is_none());
    Ok(())
}
