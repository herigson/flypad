//! `fdctl screen`: uploads to the controller's screen an image already in its format, like the factory one
//! that Space Station installs. Without `--send`, it only checks the file.

use anyhow::{Context, Result};
use clap::Args;
use fd_control::screen::Stage;
use fd_control::Controller;
use fd_proto::screen::Clip;
use hidapi::HidApi;
use std::path::PathBuf;

#[derive(Args)]
pub struct ScreenArgs {
    /// The model's factory image: `default_screen_image_<model>.bin`
    #[arg(long = "factory")]
    file: PathBuf,
    /// Really upload it (controller on the cable). The controller changes its image and restarts
    #[arg(long = "send")]
    send: bool,
}

pub fn run(api: &HidApi, verbose: bool, args: ScreenArgs) -> Result<()> {
    let data = std::fs::read(&args.file).with_context(|| format!("reading {}", args.file.display()))?;
    let clip = Clip::factory(data).context("this file is not a factory image for the screen")?;
    println!("{} frames, {} bytes", clip.len(), clip.bytes().len());
    if !args.send {
        println!("Nothing was sent (use --send).");
        return Ok(());
    }
    let mut last = None;
    Controller::open(api, verbose)?.upload_screen(&clip, &mut |stage, done, total| {
        let percent = done * 100 / total.max(1);
        if last != Some((stage, percent)) {
            last = Some((stage, percent));
            match stage {
                Stage::Waiting => println!("Waiting for the screen's port..."),
                Stage::Erasing => println!("Erasing {percent}%"),
                Stage::Writing => println!("Sending {percent}%"),
                Stage::Finishing => println!("Checking..."),
            }
        }
    })?;
    println!("Done: the controller will restart.");
    Ok(())
}
