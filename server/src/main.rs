mod admin;
mod announce;
mod api;
mod auth;
mod config;
mod body;
mod captions;
mod collections;
mod custom;
mod db;
mod duplicates;
mod edit;
mod log;
mod doubles;
mod performers;
mod pages;
mod picks;
mod sparks;
mod pairing;
mod pairs;
mod ladder;
mod people_find;
mod runs;
mod filters;
#[cfg(test)]
mod folder_tests;
mod folders;
mod found;
mod for_you;
mod frames;
mod recommend;
mod results;
mod unsure;
mod tracks;
mod guide;
mod icons;
mod learn;
mod index;
mod lookup;
mod measure;
mod media;
mod merge;
mod moments;
mod moods;
mod profiles;
#[cfg(test)] mod mood_tests;
mod news;
mod phash;
mod pictures;
mod play;
mod plugin_api;
mod better;
mod plugins;
mod holds;
mod load;
mod machine;
mod remote;
mod problem;
mod programs;
mod scan;
mod scenes;
mod serve;
mod services;
mod sources;
mod stash;
mod stash_live;
mod stash_find;
mod stash_api;
mod stash_copy;
mod stash_sync;
mod stash_send;
mod stash_leave;
mod stash_pictures;
mod system;
mod studios;
mod tags;
mod examples;
mod groups;
mod themes;
mod speed;
mod timing;
mod trash;
mod unreadable;
mod tree;
mod trial;
mod work;
mod worker;
mod service;
mod wake;
mod visual;
mod visual_api;
mod screens;
mod visual_many;
mod visual_points;
mod visual_fast;
mod vision;
mod disk;
#[cfg(test)]
mod visual_tests;
#[cfg(test)]
mod screen_tests;

#[cfg(test)]
mod file_tests;
#[cfg(test)]
mod lookup_tests;
#[cfg(test)]
mod plugin_api_tests;
#[cfg(test)]
mod plugin_tests;
#[cfg(test)]
mod found_tests;
#[cfg(test)]
mod recommend_tests;
#[cfg(test)]
mod pick_tests;
#[cfg(test)]
mod spark_tests;
#[cfg(test)]
mod source_tests;
#[cfg(test)]
mod track_tests;
#[cfg(test)]
mod vision_tests;
#[cfg(test)]
mod example_tests;
#[cfg(test)]
mod stash_copy_tests;
#[cfg(test)]
mod stash_sync_tests;
#[cfg(test)]
mod stash_leave_tests;
#[cfg(test)]
mod stash_pictures_tests;
#[cfg(test)]
mod stash_send_tests;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result};
pub use serve::{App, Play, Ticket};
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "alcova", version, about = "A fast home for your video library")]
struct Args {
    /// Where Alcova keeps its own files
    #[arg(long, global = true, env = "ALCOVA_DATA", default_value = "data/v1")]
    data: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Starts the server
    Serve {
        /// Overrides the address in config.toml
        #[arg(long)]
        listen: Option<std::net::SocketAddr>,
        /// Makes a new link for setting the administrator's name and password, if it was forgotten
        #[arg(long)]
        set_up_again: bool,
        /// Keeps where the time of each request goes from the start, for finding what is slow. Also a switch under Settings, System, Speed
        #[arg(long)]
        timings: bool,
        /// Tells apps on the network to come to this port, if something in front of Alcova is what they can reach
        #[arg(long)]
        announce_port: Option<u16>,
    },
    /// Prints the description of the API (OpenAPI)
    Openapi,
    /// Takes plugins' heavy jobs from an Alcova server, on a worker machine
    Worker {
        #[command(subcommand)]
        what: WorkerCommand,
    },
    /// Converts one video for a player; the server starts these itself
    #[command(hide = true)]
    Play,
    /// Looks at one video file; the server starts these itself
    #[command(hide = true)]
    Look,
    /// Cuts single frames for the server
    #[command(hide = true)]
    Frames,
    /// Moves everything from Stash, which is only read. Without --start it only looks
    MoveFromStash {
        /// Stash's database, stash-go.sqlite
        database: PathBuf,
        /// Stash's blobs folder
        #[arg(long)]
        pictures: Option<PathBuf>,
        /// A folder that has another name here: /data=/mnt/videos
        #[arg(long, value_parser = pair)]
        map: Vec<(String, String)>,
        /// Leave tags behind whose description has this text
        #[arg(long)]
        leave_tags: Vec<String>,
        /// Who gets the ratings, favourites and history
        #[arg(long, default_value = "Owner")]
        owner: String,
        #[arg(long)]
        start: bool,
    },
}

#[derive(Subcommand)]
enum WorkerCommand {
    /// Joins a server with the code of a setup line, then works. The setup line runs this itself
    Join { server: String, code: String },
    /// Works, until it is removed in Alcova: what the service runs
    Run,
    /// Starts it by itself, without a window: what Windows runs when its user logs in
    #[command(hide = true)]
    Start,
    /// The work itself, which `run` starts again on Windows when it stops or has a new program
    #[command(hide = true)]
    Work,
}

fn pair(s: &str) -> Result<(String, String), String> {
    let (a, b) = s.split_once('=').ok_or("use /name/in/stash=/name/here")?;
    Ok((a.trim_end_matches('/').into(), b.trim_end_matches(std::path::is_separator).into()))
}

/// Works here. Windows can't replace a running program, so there another one stays beside it.
fn work_here(home: &std::path::Path) -> Result<()> { if cfg!(windows) { service::keep(home) } else { machine::run(home) } }

fn main() -> Result<()> {
    let args = Args::parse();
    match args.command {
        Command::Serve { listen, set_up_again, timings, announce_port } => return serve::run(&args.data, listen, set_up_again, timings, announce_port),
        Command::Openapi => println!("{}", serve::description()),
        Command::Worker { what: WorkerCommand::Join { server, code } } => {
            let home = service::home()?;
            if !machine::join(&home, &server, &code, true)? { return work_here(&home) }
        }
        Command::Worker { what: WorkerCommand::Run } => return work_here(&service::home()?),
        Command::Worker { what: WorkerCommand::Start } => return service::start(&service::home()?),
        Command::Worker { what: WorkerCommand::Work } => return machine::run(&service::home()?),
        Command::Play => return play::helper(),
        Command::Look => return media::helper(),
        Command::Frames => return media::frames(),
        Command::MoveFromStash { database, pictures, map, leave_tags, owner, start } => {
            let o = stash::Options { database, pictures, keep: Default::default(), known: Default::default(), map, leave: leave_tags, owner };
            let l = stash::look(&o)?;
            println!("In Stash:");
            for (what, n) in &l.counts { println!("  {n:>8} {what}"); }
            for f in &l.folders { println!("Folder {}: {} of {} files tried are in {}", f.in_stash, f.found, f.tried, f.here); }
            for (who, n) in &l.plugin_tags {
                let stays = o.leave.iter().any(|t| who.to_lowercase().contains(&t.to_lowercase()));
                println!("{n} tags were made by {who}: {}", if stays { "left behind".into() } else { format!("moved, unless you add --leave-tags \"{who}\"") });
            }
            for w in &l.warnings { println!("Note: {w}"); }
            if !start {
                println!("Nothing was changed. Add --start to move.");
                return Ok(());
            }
            // Everything in here is private, so nobody else on this computer gets to read it.
            std::fs::create_dir_all(&args.data).with_context(|| format!("making {}", args.data.display()))?;
            system::only_for_me(&args.data)?;
            let t = std::time::Instant::now();
            let r = stash::run(&o, &args.data, &|s| println!("{s}"))?;
            println!("Moved in {:.1} s. {} comparisons with Stash, no differences.", t.elapsed().as_secs_f32(), r.checks);
            for (what, n) in &r.moved { println!("  {n:>8} {}", what.replace('_', " ")); }
            for (what, v) in r.left_behind.iter().filter(|x| !x.1.is_empty()) { println!("Left behind, {what}: {}", v.len()); }
            if !r.archived.is_empty() { println!("No place for these yet, so they stay in {}: {}", r.archive, r.archived.iter().map(|(t, n)| format!("{t} ({n})")).collect::<Vec<_>>().join(", ")); }
        }
    }
    Ok(())
}
