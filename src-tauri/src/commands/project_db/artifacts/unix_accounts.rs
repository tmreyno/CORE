// =============================================================================
// CORE-FFX - Forensic File Explorer
// Copyright (c) 2024-2026 CORE-FFX Project Contributors
// Licensed under MIT License - see LICENSE file for details
// =============================================================================

use super::{
    insert_joined_metadata, push_unique_limited, truncate_metadata_value, UNIX_REGULAR_USER_MAX_UID,
};
use std::collections::BTreeMap;

const UNIX_REGULAR_USER_MIN_UID: u32 = 1000;

#[derive(Default)]
struct UnixAccountMetadata {
    user_count: usize,
    regular_user_count: usize,
    login_user_count: usize,
    group_count: usize,
    shadow_entry_count: usize,
    password_hash_user_count: usize,
    password_locked_user_count: usize,
    password_disabled_user_count: usize,
    password_empty_user_count: usize,
    users: Vec<String>,
    regular_users: Vec<String>,
    login_users: Vec<String>,
    password_hash_users: Vec<String>,
    password_locked_users: Vec<String>,
    password_disabled_users: Vec<String>,
    password_empty_users: Vec<String>,
    password_hash_algorithms: Vec<String>,
    home_directories: Vec<String>,
    login_shells: Vec<String>,
    groups: Vec<String>,
    admin_groups: Vec<String>,
    group_members: Vec<String>,
    min_uid: Option<u32>,
    max_uid: Option<u32>,
    root_present: bool,
}

pub(super) fn parse_unix_account_metadata(source_id: &str, text: &str) -> BTreeMap<String, String> {
    let mut values = UnixAccountMetadata::default();
    let config_type = if source_id.ends_with("/etc/group")
        || source_id.ends_with("/private/etc/group")
    {
        parse_unix_group_metadata(text, &mut values);
        "unix-group"
    } else if source_id.ends_with("/etc/shadow") || source_id.ends_with("/private/etc/shadow") {
        parse_unix_shadow_metadata(text, &mut values);
        "unix-shadow"
    } else if source_id.ends_with("/etc/gshadow") || source_id.ends_with("/private/etc/gshadow") {
        parse_unix_gshadow_metadata(text, &mut values);
        "unix-gshadow"
    } else {
        parse_unix_passwd_metadata(text, &mut values);
        "unix-passwd"
    };

    unix_account_metadata_to_map(values, config_type)
}

fn parse_unix_passwd_metadata(text: &str, values: &mut UnixAccountMetadata) {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 7 {
            continue;
        }
        let name = fields[0].trim();
        let uid = fields[2].trim().parse::<u32>().ok();
        let gid = fields[3].trim();
        let gecos = fields[4].trim();
        let home = fields[5].trim();
        let shell = fields[6].trim();
        if name.is_empty() {
            continue;
        }

        values.user_count = values.user_count.saturating_add(1);
        if name == "root" {
            values.root_present = true;
        }
        if let Some(uid) = uid {
            values.min_uid = Some(values.min_uid.map_or(uid, |current| current.min(uid)));
            values.max_uid = Some(values.max_uid.map_or(uid, |current| current.max(uid)));
        }
        push_unique_limited(
            &mut values.users,
            truncate_metadata_value(&format!("{name}:uid={}", uid.unwrap_or(0)), 120),
        );

        if is_unix_regular_user(uid) {
            values.regular_user_count = values.regular_user_count.saturating_add(1);
            let display_name = if gecos.is_empty() {
                name.to_string()
            } else {
                format!("{name} ({gecos})")
            };
            push_unique_limited(
                &mut values.regular_users,
                truncate_metadata_value(&display_name, 120),
            );
        }
        if is_unix_login_shell(shell) {
            values.login_user_count = values.login_user_count.saturating_add(1);
            push_unique_limited(
                &mut values.login_users,
                truncate_metadata_value(&format!("{name}:uid={}:gid={gid}", uid.unwrap_or(0)), 120),
            );
            push_unique_limited(
                &mut values.login_shells,
                truncate_metadata_value(shell, 120),
            );
        }
        if !home.is_empty() && home != "/" && home != "/nonexistent" {
            push_unique_limited(
                &mut values.home_directories,
                truncate_metadata_value(home, 160),
            );
        }
    }
}

fn parse_unix_group_metadata(text: &str, values: &mut UnixAccountMetadata) {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 4 {
            continue;
        }
        let name = fields[0].trim();
        let gid = fields[2].trim();
        let members = fields[3].trim();
        if name.is_empty() {
            continue;
        }

        values.group_count = values.group_count.saturating_add(1);
        push_unique_limited(
            &mut values.groups,
            truncate_metadata_value(&format!("{name}:gid={gid}"), 120),
        );
        if is_unix_admin_group(name) {
            push_unique_limited(
                &mut values.admin_groups,
                truncate_metadata_value(&format!("{name}:members={members}"), 160),
            );
        }
        if !members.is_empty() {
            push_unique_limited(
                &mut values.group_members,
                truncate_metadata_value(&format!("{name}={members}"), 160),
            );
        }
    }
}

fn parse_unix_shadow_metadata(text: &str, values: &mut UnixAccountMetadata) {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 2 {
            continue;
        }
        let name = fields[0].trim();
        let credential = fields[1].trim();
        if name.is_empty() {
            continue;
        }

        values.shadow_entry_count = values.shadow_entry_count.saturating_add(1);
        match unix_shadow_password_status(credential) {
            UnixShadowPasswordStatus::HasHash(algorithm) => {
                values.password_hash_user_count = values.password_hash_user_count.saturating_add(1);
                push_unique_limited(
                    &mut values.password_hash_users,
                    truncate_metadata_value(name, 120),
                );
                push_unique_limited(&mut values.password_hash_algorithms, algorithm.to_string());
            }
            UnixShadowPasswordStatus::Locked => {
                values.password_locked_user_count =
                    values.password_locked_user_count.saturating_add(1);
                push_unique_limited(
                    &mut values.password_locked_users,
                    truncate_metadata_value(name, 120),
                );
            }
            UnixShadowPasswordStatus::Disabled => {
                values.password_disabled_user_count =
                    values.password_disabled_user_count.saturating_add(1);
                push_unique_limited(
                    &mut values.password_disabled_users,
                    truncate_metadata_value(name, 120),
                );
            }
            UnixShadowPasswordStatus::Empty => {
                values.password_empty_user_count =
                    values.password_empty_user_count.saturating_add(1);
                push_unique_limited(
                    &mut values.password_empty_users,
                    truncate_metadata_value(name, 120),
                );
            }
        }
    }
}

fn parse_unix_gshadow_metadata(text: &str, values: &mut UnixAccountMetadata) {
    for raw_line in text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split(':').collect();
        if fields.len() < 4 {
            continue;
        }
        let name = fields[0].trim();
        let admins = fields[2].trim();
        let members = fields[3].trim();
        if name.is_empty() {
            continue;
        }

        values.group_count = values.group_count.saturating_add(1);
        push_unique_limited(&mut values.groups, truncate_metadata_value(name, 120));
        if !admins.is_empty() {
            push_unique_limited(
                &mut values.admin_groups,
                truncate_metadata_value(&format!("{name}:admins={admins}"), 160),
            );
        }
        if !members.is_empty() {
            push_unique_limited(
                &mut values.group_members,
                truncate_metadata_value(&format!("{name}={members}"), 160),
            );
        }
    }
}

enum UnixShadowPasswordStatus {
    HasHash(&'static str),
    Locked,
    Disabled,
    Empty,
}

fn unix_shadow_password_status(credential: &str) -> UnixShadowPasswordStatus {
    let credential = credential.trim();
    if credential.is_empty() {
        return UnixShadowPasswordStatus::Empty;
    }
    if credential.starts_with('!') {
        return UnixShadowPasswordStatus::Locked;
    }
    if credential.starts_with('*') {
        return UnixShadowPasswordStatus::Disabled;
    }
    UnixShadowPasswordStatus::HasHash(unix_shadow_hash_algorithm(credential))
}

fn unix_shadow_hash_algorithm(credential: &str) -> &'static str {
    if credential.starts_with("$y$") {
        "yescrypt"
    } else if credential.starts_with("$6$") {
        "sha512-crypt"
    } else if credential.starts_with("$5$") {
        "sha256-crypt"
    } else if credential.starts_with("$2a$")
        || credential.starts_with("$2b$")
        || credential.starts_with("$2y$")
    {
        "bcrypt"
    } else if credential.starts_with("$1$") {
        "md5-crypt"
    } else {
        "traditional-crypt"
    }
}

fn is_unix_regular_user(uid: Option<u32>) -> bool {
    uid.is_some_and(|uid| (UNIX_REGULAR_USER_MIN_UID..UNIX_REGULAR_USER_MAX_UID).contains(&uid))
}

fn is_unix_login_shell(shell: &str) -> bool {
    let shell = shell.trim();
    !shell.is_empty()
        && !shell.ends_with("/nologin")
        && !shell.ends_with("/false")
        && shell != "nologin"
        && shell != "false"
}

pub(super) fn is_unix_admin_group(name: &str) -> bool {
    matches!(name, "admin" | "sudo" | "wheel" | "staff")
}

fn unix_account_metadata_to_map(
    values: UnixAccountMetadata,
    config_type: &str,
) -> BTreeMap<String, String> {
    let mut metadata = BTreeMap::new();
    metadata.insert(
        "system.accountConfigType".to_string(),
        config_type.to_string(),
    );
    if values.user_count > 0 {
        metadata.insert(
            "system.localUserCount".to_string(),
            values.user_count.to_string(),
        );
    }
    if values.regular_user_count > 0 {
        metadata.insert(
            "system.regularUserCount".to_string(),
            values.regular_user_count.to_string(),
        );
    }
    if values.login_user_count > 0 {
        metadata.insert(
            "system.loginUserCount".to_string(),
            values.login_user_count.to_string(),
        );
    }
    if values.group_count > 0 {
        metadata.insert(
            "system.localGroupCount".to_string(),
            values.group_count.to_string(),
        );
    }
    if values.shadow_entry_count > 0 {
        metadata.insert(
            "system.shadowEntryCount".to_string(),
            values.shadow_entry_count.to_string(),
        );
    }
    if values.password_hash_user_count > 0 {
        metadata.insert(
            "system.passwordHashUserCount".to_string(),
            values.password_hash_user_count.to_string(),
        );
    }
    if values.password_locked_user_count > 0 {
        metadata.insert(
            "system.passwordLockedUserCount".to_string(),
            values.password_locked_user_count.to_string(),
        );
    }
    if values.password_disabled_user_count > 0 {
        metadata.insert(
            "system.passwordDisabledUserCount".to_string(),
            values.password_disabled_user_count.to_string(),
        );
    }
    if values.password_empty_user_count > 0 {
        metadata.insert(
            "system.passwordEmptyUserCount".to_string(),
            values.password_empty_user_count.to_string(),
        );
    }
    if values.root_present {
        metadata.insert("system.rootAccountPresent".to_string(), "true".to_string());
    }
    if let (Some(min_uid), Some(max_uid)) = (values.min_uid, values.max_uid) {
        metadata.insert(
            "system.userUidRange".to_string(),
            format!("{min_uid}-{max_uid}"),
        );
    }
    insert_joined_metadata(&mut metadata, "system.localUsers", &values.users);
    insert_joined_metadata(&mut metadata, "system.regularUsers", &values.regular_users);
    insert_joined_metadata(&mut metadata, "system.loginUsers", &values.login_users);
    insert_joined_metadata(
        &mut metadata,
        "system.passwordHashUsers",
        &values.password_hash_users,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.passwordLockedUsers",
        &values.password_locked_users,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.passwordDisabledUsers",
        &values.password_disabled_users,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.passwordEmptyUsers",
        &values.password_empty_users,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.passwordHashAlgorithms",
        &values.password_hash_algorithms,
    );
    insert_joined_metadata(
        &mut metadata,
        "system.homeDirectories",
        &values.home_directories,
    );
    insert_joined_metadata(&mut metadata, "system.loginShells", &values.login_shells);
    insert_joined_metadata(&mut metadata, "system.localGroups", &values.groups);
    insert_joined_metadata(&mut metadata, "system.adminGroups", &values.admin_groups);
    insert_joined_metadata(&mut metadata, "system.groupMembers", &values.group_members);
    metadata
}
