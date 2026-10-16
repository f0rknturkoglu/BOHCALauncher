//! Bounded upstream inventory parser shared by file imports and the verified helper.
use super::*;
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct EpicItem {
    app_name: String,
    app_title: String,
    metadata: EpicIdentity,
    #[serde(default)]
    dlcs: Vec<EpicItem>,
}
#[derive(Deserialize)]
struct EpicIdentity {
    id: String,
    namespace: String,
    #[serde(default, rename = "mainGameItem")]
    main_game: Option<serde::de::IgnoredAny>,
    #[serde(default)]
    categories: Vec<EpicCategory>,
}
#[derive(Deserialize)]
struct EpicCategory {
    path: String,
}
#[derive(Deserialize)]
struct GogItem {
    product_id: String,
    title: String,
    #[serde(default)]
    dlcs: Vec<GogItem>,
}
fn identifier(value: &str) -> Result<()> {
    ensure!(
        !value.is_empty()
            && value.len() <= 256
            && value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')),
        "Invalid inventory product identifier"
    );
    Ok(())
}
fn append(
    result: &mut ManualAccountInventory,
    id: String,
    title: String,
    identity: BTreeMap<String, String>,
    cancel: &AtomicBool,
) -> Result<()> {
    check_cancel(cancel)?;
    ensure!(
        result.snapshot.games.len() < 100_000,
        "Inventory exceeds 100,000 records"
    );
    identifier(&id)?;
    // Real provider titles may contain tabs/line breaks. Normalize display whitespace,
    // while rejecting non-whitespace control characters instead of persisting them.
    ensure!(
        !title.chars().any(|c| c.is_control() && !c.is_whitespace()),
        "Invalid inventory title"
    );
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    ensure!(
        !title.trim().is_empty() && title.len() <= 2048 && !title.chars().any(char::is_control),
        "Invalid inventory title"
    );
    ensure!(
        !result.identities.contains_key(&id),
        "Duplicate inventory product identifier; no records imported"
    );
    result.identities.insert(id.clone(), identity.clone());
    result.snapshot.games.push(DiscoveredGame {
        identities: identity,
        source_id: id,
        title,
        install_path: None,
        executable: None,
        launch: None,
        owned: true,
        subscription: false,
        imported_playtime_seconds: None,
    });
    Ok(())
}
fn epic(
    result: &mut ManualAccountInventory,
    item: EpicItem,
    dlc: bool,
    depth: usize,
    cancel: &AtomicBool,
) -> Result<()> {
    ensure!(depth <= 4, "Inventory nesting exceeds limit");
    identifier(&item.metadata.id)?;
    identifier(&item.metadata.namespace)?;
    let content = if dlc || item.metadata.main_game.is_some() {
        "dlc"
    } else if item
        .metadata
        .categories
        .iter()
        .any(|c| c.path.contains("demo"))
    {
        "demo"
    } else if item
        .metadata
        .categories
        .iter()
        .any(|c| c.path.contains("bundle"))
    {
        "bundle"
    } else {
        "game"
    };
    append(
        result,
        item.app_name,
        item.app_title,
        BTreeMap::from([
            ("namespace".into(), item.metadata.namespace),
            ("catalog_id".into(), item.metadata.id),
            ("content_type".into(), content.into()),
        ]),
        cancel,
    )?;
    for child in item.dlcs {
        epic(result, child, true, depth + 1, cancel)?;
    }
    Ok(())
}
fn gog(
    result: &mut ManualAccountInventory,
    item: GogItem,
    dlc: bool,
    depth: usize,
    cancel: &AtomicBool,
) -> Result<()> {
    ensure!(depth <= 4, "Inventory nesting exceeds limit");
    let id: u64 = item
        .product_id
        .parse()
        .context("Invalid GOG numeric product ID")?;
    ensure!(id > 0, "Invalid GOG numeric product ID");
    append(
        result,
        id.to_string(),
        item.title,
        BTreeMap::from([
            ("product_id".into(), id.to_string()),
            (
                "content_type".into(),
                if dlc { "dlc" } else { "game" }.into(),
            ),
        ]),
        cancel,
    )?;
    for child in item.dlcs {
        gog(result, child, true, depth + 1, cancel)?;
    }
    Ok(())
}
pub fn read(source: Source, path: &Path, cancel: &AtomicBool) -> Result<ManualAccountInventory> {
    ensure!(
        matches!(source, Source::Epic | Source::Gog),
        "Unsupported inventory format"
    );
    check_cancel(cancel)?;
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .context("Open selected inventory export")?
        .take(32 * 1024 * 1024 + 1)
        .read_to_end(&mut bytes)
        .context("Read selected inventory export")?;
    ensure!(bytes.len() <= 32 * 1024 * 1024, "Inventory exceeds 32 MiB");
    parse(source, &bytes, cancel)
}
pub fn parse(source: Source, bytes: &[u8], cancel: &AtomicBool) -> Result<ManualAccountInventory> {
    ensure!(
        matches!(source, Source::Epic | Source::Gog) && bytes.len() <= 32 * 1024 * 1024,
        "Unsupported inventory format or size"
    );
    check_cancel(cancel)?;
    let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    let mut result=ManualAccountInventory{snapshot:Snapshot{source,scope:SnapshotScope::ImportedAccount,complete:false,warnings:vec!["User-selected snapshot: completeness, account identity and current ownership unverified; no revocations or installation inference.".into()],games:vec![]},identities:BTreeMap::new()};
    // Unknown export fields (serials, download URLs, paths, etc.) are ignored, never persisted.
    if source == Source::Epic {
        let items: Vec<EpicItem> = serde_json::from_slice(bytes)
            .map_err(|_| anyhow::anyhow!("Invalid Legendary list --json inventory format"))?;
        ensure!(items.len() <= 100_000, "Inventory exceeds record limit");
        for item in items {
            epic(&mut result, item, false, 0, cancel)?;
        }
    } else {
        let items: Vec<GogItem> = serde_json::from_slice(bytes)
            .map_err(|_| anyhow::anyhow!("Invalid LGOGDownloader --list=json inventory format"))?;
        ensure!(items.len() <= 100_000, "Inventory exceeds record limit");
        for item in items {
            gog(&mut result, item, false, 0, cancel)?;
        }
    }
    ensure!(
        !result.snapshot.games.is_empty(),
        "Empty inventory is not evidence of revoked ownership; library preserved"
    );
    Ok(result)
}
