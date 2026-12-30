use super::{
    ServerEdit, ServerEntry, ServerList, ServerListFile, ServerListWarning, VanillaServerList, backup_path,
    nbt::decode_root,
};
use crate::game_profile::GameProfileError;
use valkyria_nbt::{NbtCompound, NbtTag, write_named_root_nbt};
use std::fs;
use crate::test_dir::TestDir;

fn save(index: Option<usize>) -> ServerEdit {
    ServerEdit::Save { index, name: "Edited".into(), ip: "new.example:1234".into(), accept_textures: Some(false) }
}

#[test]
fn drag_inserts_across_multiple_rows_and_persists_both_directions() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.dat");
    let mut file = ServerListFile::open(&path);
    file.apply(ServerEdit::Remove(0)).unwrap();
    for name in ["A","B","C","D"] {
        file.apply(ServerEdit::Save { index:None, name:name.into(), ip:"same.example".into(), accept_textures:None }).unwrap();
    }
    for (from,to,order) in [(0,2,["B","C","A","D"]),(3,0,["D","B","C","A"])] {
        assert_eq!(file.apply(ServerEdit::Move {from,to}).unwrap(),Some(to));
        let reopened = ServerListFile::open(&path);
        assert_eq!(reopened.entries().iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),order);
    }
}

#[test]
fn fresh_missing_file_is_the_only_case_that_seeds_the_local_server() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.dat");
    let mut file = ServerListFile::open(&path);
    assert_eq!(file.entries(), VanillaServerList::default().entries());
    assert_eq!(file.warning(), None);
    assert!(!path.exists());
    assert_eq!(file.apply(ServerEdit::Remove(0)).unwrap(), None);
    assert!(file.entries().is_empty());
    assert!(ServerListFile::open(&path).entries().is_empty());
    assert_eq!(file.apply(save(None)).unwrap(), Some(0));
    assert_eq!(VanillaServerList::load(&path).unwrap().entries(), file.entries());
    assert!(VanillaServerList::load(backup_path(&path)).unwrap().is_empty());
}

#[test]
fn invalid_nbt_never_becomes_an_empty_writable_list() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.dat");
    let mut bad_root = NbtCompound::new();
    let mut bad_entry = ServerEntry::new("One", "example.org").to_nbt();
    bad_entry.set_int("icon", 42);
    bad_root.set_list("servers", vec![NbtTag::Compound(bad_entry)]);
    let mut malformed = vec![];
    write_named_root_nbt(&mut malformed, "", &bad_root).unwrap();
    let mut trailing = VanillaServerList::default().to_nbt_bytes().unwrap();
    trailing.push(0);
    for data in [vec![], vec![10, 0, 0, 0], vec![10, 0, 0, 9, 0], malformed, trailing] {
        fs::write(&path, &data).unwrap();
        let mut file = ServerListFile::open(&path);
        assert_eq!(file.warning(), Some(ServerListWarning::Unreadable));
        assert!(file.entries().is_empty());
        assert!(matches!(file.apply(save(None)), Err(GameProfileError::ServerListReadOnly)));
        assert!(VanillaServerList::default().save(&path).is_err());
        assert_eq!(fs::read(&path).unwrap(), data);
        assert!(!backup_path(&path).exists());
    }
}

#[test]
fn valid_backup_is_available_read_only_until_primary_is_repaired() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.dat");
    let mut list = VanillaServerList::default();
    list.add_server("Backup", "backup.example");
    let valid = list.to_nbt_bytes().unwrap();
    fs::write(backup_path(&path), &valid).unwrap();
    fs::write(&path, b"broken").unwrap();
    let mut file = ServerListFile::open(&path);
    assert_eq!(file.warning(), Some(ServerListWarning::UsingBackup));
    assert_eq!(file.entries(), list.entries());
    assert!(!file.can_edit());
    assert!(file.apply(ServerEdit::Remove(0)).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"broken");
    assert_eq!(fs::read(backup_path(&path)).unwrap(), valid);
    fs::write(&path, &valid).unwrap();
    file.reload();
    assert!(file.can_edit());
    assert_eq!(file.warning(), None);
    assert_eq!(file.apply(ServerEdit::Remove(0)).unwrap(), Some(0));
    assert_eq!(fs::read(backup_path(&path)).unwrap(), valid);
}

#[test]
fn index_edits_preserve_icon_visibility_and_unknown_tags_even_for_duplicate_addresses() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.dat");
    let mut root = NbtCompound::new();
    root.set_int("rootFlag", 7);
    let mut row = ServerEntry::new("Same", "example.org").with_icon("png").with_hide_address(Some(true)).to_nbt();
    row.set_long("customCounter", 42);
    let mut second = row.clone();
    second.set_long("customCounter", 43);
    root.set_list("servers", vec![NbtTag::Compound(row), NbtTag::Compound(second)]);
    let mut original = vec![];
    write_named_root_nbt(&mut original, "servers-root", &root).unwrap();
    fs::write(&path, &original).unwrap();
    let mut file = ServerListFile::open(&path);
    assert_eq!(file.apply(save(Some(1))).unwrap(), Some(1));
    assert_eq!(fs::read(backup_path(&path)).unwrap(), original);
    let updated = &file.entries()[1];
    assert_eq!(updated.icon.as_deref(), Some("png"));
    assert_eq!(updated.accept_textures, Some(false));
    assert!(updated.is_address_hidden());
    assert_eq!(file.apply(ServerEdit::Move { from: 1, to: 0 }).unwrap(), Some(0));
    file.apply(ServerEdit::PackPolicy { index: 0, accept_textures: None }).unwrap();
    assert_eq!(file.apply(ServerEdit::Remove(1)).unwrap(), Some(0));
    let (name, loaded) = decode_root(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(name, "servers-root");
    assert_eq!(loaded.get_int("rootFlag"), Some(7));
    let [NbtTag::Compound(entry)] = loaded.get_list("servers").unwrap() else { panic!() };
    assert_eq!(entry.get_string("name"), Some("Edited"));
    assert_eq!(entry.get_string("ip"), Some("new.example:1234"));
    assert_eq!(entry.get_long("customCounter"), Some(43));
    assert!(entry.get("acceptTextures").is_none());
    assert_eq!(entry.get_string("icon"), Some("png"));
    assert_eq!(entry.get_bool("hideAddress"), Some(true));
}

#[test]
fn failed_backup_and_stale_indices_cannot_mutate_memory_or_disk() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.dat");
    let old = VanillaServerList::default();
    old.save(&path).unwrap();
    let mut file = ServerListFile::open(&path);
    assert!(file.apply(save(Some(usize::MAX))).is_err());
    fs::create_dir(backup_path(&path)).unwrap();
    assert!(file.apply(save(Some(0))).is_err());
    assert_eq!(file.warning(), Some(ServerListWarning::SaveFailed));
    assert_eq!(file.entries(), old.entries());
    assert_eq!(VanillaServerList::load(&path).unwrap(), old);
    fs::remove_dir(backup_path(&path)).unwrap();
    let replacement = VanillaServerList::empty();
    replacement.save(&path).unwrap();
    assert!(matches!(file.apply(save(Some(0))), Err(GameProfileError::ServerListChanged)));
    assert_eq!(file.warning(), Some(ServerListWarning::Changed));
    assert_eq!(file.entries(), old.entries());
    assert_eq!(VanillaServerList::load(&path).unwrap(), replacement);
    file.reload();
    assert!(file.entries().is_empty());
}

#[test]
fn json_and_nbt_share_rich_entries_and_reject_corrupt_json() {
    let fixture = TestDir::new();
    let path = fixture.path().join("servers.json");
    let original = br#"{"servers":[{"name":"Old","ip":"example.org"}]}"#;
    fs::write(&path, original).unwrap();
    let mut json = ServerList::load(&path).unwrap();
    let entry = ServerEntry::new("New", "other.example").with_icon("icon").with_hide_address(Some(false));
    json.add(entry.clone());
    json.save(&path).unwrap();
    assert_eq!(fs::read(backup_path(&path)).unwrap(), original);
    let mut list = VanillaServerList::empty();
    list.add_entry(ServerList::load(&path).unwrap().remove(1).unwrap());
    assert_eq!(VanillaServerList::from_nbt_bytes(&list.to_nbt_bytes().unwrap()).unwrap().entries(), &[entry]);
    fs::write(&path, b"{").unwrap();
    assert!(json.save(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"{");
    assert_eq!(fs::read(backup_path(&path)).unwrap(), original);
}
