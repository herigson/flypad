//! `fdctl activate`, `rename` and `restore`: switch or change the controller's **active** profile.
//! The hardware logic is in `fd-control` (the same the app uses); this is only the conversation.
//!
//! `rename` and `restore`, always in this order:
//! 1. read the current block and save a backup (`--backups`, by default the app's folder);
//! 2. send only the 20-byte packets that changed (0xA4 + 0xA5);
//! 3. read again and say whether the controller returns the new block;
//! 4. with `--save`, store it in permanent memory (0xA6, new version).

use anyhow::{bail, Context, Result};
use clap::Args;
use fd_control::{backup, new_version, Controller};
use fd_proto::profile::{self, light, write};
use hidapi::HidApi;
use std::path::PathBuf;

#[derive(Args)]
pub struct Target {
    /// Profile (1-4); it has to be the active one
    #[arg(long = "profile")]
    slot: u8,
    /// Also store it in the controller's permanent memory
    #[arg(long = "save")]
    save: bool,
    /// Backup folder (default: %LOCALAPPDATA%\FlyPad\copias, the app's own)
    #[arg(long = "backups")]
    backups: Option<PathBuf>,
    /// Only read and show the packets that would be sent; nothing changes
    #[arg(long = "dry-run", conflicts_with = "save")]
    dry_run: bool,
}

#[derive(Args)]
pub struct RenameArgs {
    #[command(flatten)]
    target: Target,
    /// New name (up to 10 characters)
    #[arg(long = "name")]
    name: String,
}

#[derive(Args)]
pub struct RestoreArgs {
    #[command(flatten)]
    target: Target,
    /// Block saved before (`profile-N.bin` from `fdctl profiles --out`, or a backup)
    #[arg(long = "file")]
    file: PathBuf,
}

/// Switches the active profile (0xA2). Lights, buttons and triggers become the chosen profile's.
pub fn activate(api: &HidApi, verbose: bool, slot: u8) -> Result<()> {
    let slot = slot_index(slot)?;
    let ctl = Controller::open(api, verbose)?;
    let before = ctl.slots()?.active;
    ctl.activate(slot)?;
    println!("active profile: {} → {}", before + 1, slot + 1);
    Ok(())
}

pub fn rename(api: &HidApi, verbose: bool, args: RenameArgs) -> Result<()> {
    let name = args.name;
    apply_change(api, verbose, &args.target, |block| {
        write::set_name(block, &name)?;
        Ok(())
    })
}

pub fn restore(api: &HidApi, verbose: bool, args: RestoreArgs) -> Result<()> {
    let saved = std::fs::read(&args.file).with_context(|| format!("could not read {}", args.file.display()))?;
    apply_change(api, verbose, &args.target, move |block| {
        let saved = light::complete(saved, block);
        if saved.len() != block.len() {
            bail!("the file has {} bytes and the profile has {}", saved.len(), block.len());
        }
        // The version belongs to 0xA6: keep the current one instead of the backup's.
        let at = write::DATA_VERSION_OFFSET;
        let version = u16::from_le_bytes([block[at], block[at + 1]]);
        block.copy_from_slice(&saved);
        write::set_data_version(block, version);
        Ok(())
    })
}

fn slot_index(slot: u8) -> Result<u8> {
    match slot {
        1..=4 => Ok(slot - 1),
        n => bail!("there is no profile {n} (use 1 to 4)"),
    }
}

/// Reads, makes a backup, changes the block with `change`, sends the difference, checks and (optionally) stores it.
fn apply_change(api: &HidApi, verbose: bool, t: &Target, change: impl FnOnce(&mut Vec<u8>) -> Result<()>) -> Result<()> {
    let slot = slot_index(t.slot)?;
    let ctl = Controller::open(api, verbose)?;
    let slots = ctl.slots()?;
    if slots.active != slot {
        bail!("profile {} is not the active one (that is {}); switch with `fdctl activate --profile {}`", t.slot, slots.active + 1, t.slot);
    }
    let version = slots.versions[slot as usize];
    // Reading the active profile doesn't switch anything.
    let read_active = || -> Result<Vec<u8>> { Ok(ctl.read_profiles(&[slot], slot, |_, _| {})?.remove(0)) };

    let old = read_active()?;
    let dir = t.backups.clone().map_or_else(backup::default_dir, Ok)?;
    let backup = backup::save(&dir, slot, version, &old)?;
    println!("backup of the current profile: {}", backup.display());

    let mut new = old.clone();
    change(&mut new)?;
    let runs = write::changed_runs(&old, &new)?;
    if runs.is_empty() {
        // The profile in use is already as asked; it may still have to go to permanent memory.
        println!("the profile in use is already like this; no packets to send");
    } else {
        let list: Vec<String> = runs.iter().map(|r| format!("{}–{}", r.start, r.start as usize + r.packets.len() - 1)).collect();
        println!("{} changed packet(s): {}", runs.iter().map(|r| r.packets.len()).sum::<usize>(), list.join(", "));
        if t.dry_run {
            for p in write::write_commands(slot, &old, &new)? {
                // Without the report ID (`send` puts the interface's own): 5A A5, cmd, len, payload, checksum.
                let end = 4 + p.bytes[4] as usize;
                let hex: Vec<String> = p.bytes[1..end].iter().map(|b| format!("{b:02X}")).collect();
                println!("  >> {}", hex.join(" "));
            }
            println!("dry run: nothing was sent");
            return Ok(());
        }
        ctl.write_active(slot, &old, &new)?;
        let read_back = read_active()?;
        println!(
            "{}",
            if read_back == new {
                "the controller already returns the new block"
            } else if read_back == old {
                "the controller still returns the old block"
            } else {
                "the controller returns a block different from both; compare it with the backup"
            }
        );
    }

    if t.dry_run {
        return Ok(());
    }
    if t.save && !runs.is_empty() && read_active()? != new {
        bail!("not stored in permanent memory: the controller didn't end up with what was sent; turn it off and on to go back to how it was");
    }
    if t.save {
        let saved = new_version(version);
        ctl.save_active(saved)?;
        let after = ctl.slots()?.versions[slot as usize];
        println!("stored in permanent memory; version {version:04X} → {after:04X} (asked for {saved:04X})");
        // The controller writes the new version inside the block too (bytes 225-226).
        write::set_data_version(&mut new, saved);
        let stored = read_active()?;
        println!("{}", if stored == new { "what was read back matches the new block" } else { "warning: what was read back does not match the new block" });
    } else {
        println!("not stored (use --save to keep it in permanent memory)");
    }
    if let Ok(p) = profile::parse(slot, &new) {
        println!("name now: \"{}\"", p.name);
    }
    Ok(())
}
