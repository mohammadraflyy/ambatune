//! Starts the existing ambatune-server with the env contract client/src/main.rs uses, inside a
//! Job Object so the server and its yt-dlp/deno children die with the app.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject,
};

pub const DEFAULT_PORT: u16 = 7878;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Same probe as client/src/main.rs: `None` = port free, `Some(true)` = an Ambatune server answers.
pub fn ambatune_on_port(port: u16) -> Option<bool> {
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(300)).ok()?;
    // The first /health call runs `yt-dlp --version`, which can take a few seconds.
    stream.set_read_timeout(Some(Duration::from_secs(10))).ok();
    let mut reply = String::new();
    let is_ambatune = stream
        .write_all(b"GET /health HTTP/1.0\r\nHost: 127.0.0.1\r\n\r\n")
        .and_then(|()| stream.read_to_string(&mut reply))
        .is_ok_and(|_| reply.split(' ').nth(1) == Some("200") && reply.contains("\"ytdlp\""));
    Some(is_ambatune)
}

pub fn free_port() -> Result<u16, String> {
    TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .and_then(|l| l.local_addr())
        .map(|a| a.port())
        .map_err(|e| format!("No free port for Ambatune's server: {e}"))
}

/// Kills every process assigned to it when dropped (the handle closes).
struct Job(HANDLE);

// SAFETY: a job handle is a process-wide kernel handle; using and closing it from another thread is fine.
unsafe impl Send for Job {}

impl Drop for Job {
    fn drop(&mut self) {
        // SAFETY: the handle came from CreateJobObjectW and is closed once.
        unsafe { CloseHandle(self.0) };
    }
}

pub struct Server {
    pub port: u16,
    /// None when an already running Ambatune server was reused.
    _child: Option<(Child, Job)>,
}

impl Server {
    pub fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }
}

/// `exe_dir` holds ambatune-server.exe, yt-dlp.exe and deno.exe (the installed layout);
/// AMBATUNE_RESOURCES overrides where yt-dlp/deno are found (dev runs: client/resources).
pub fn start(data_dir: &Path, exe_dir: &Path) -> Result<Server, String> {
    let port = match ambatune_on_port(DEFAULT_PORT) {
        Some(true) => return Ok(Server { port: DEFAULT_PORT, _child: None }),
        Some(false) => free_port()?,
        None => DEFAULT_PORT,
    };
    let resources = std::env::var_os("AMBATUNE_RESOURCES").map_or_else(|| exe_dir.to_path_buf(), Into::into);
    let mut child = Command::new(exe_dir.join("ambatune-server.exe"))
        .env("AMBATUNE_DATA_DIR", data_dir)
        .env("AMBATUNE_YTDLP", resources.join("yt-dlp.exe"))
        .env("AMBATUNE_JS_RUNTIME", format!("deno:{}", resources.join("deno.exe").display()))
        .env("AMBATUNE_PORT", port.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("Ambatune's server could not start: {e}"))?;
    let job = kill_on_close_job(&child)?;
    // The output must be drained, or the server blocks once the pipe buffer fills.
    let out = child.stdout.take().expect("piped stdout");
    let err = child.stderr.take().expect("piped stderr");
    drain(out);
    drain(err);
    wait_healthy(port)?;
    Ok(Server { port, _child: Some((child, job)) })
}

fn drain(pipe: impl Read + Send + 'static) {
    std::thread::spawn(move || {
        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
            eprintln!("server: {line}");
        }
    });
}

fn wait_healthy(port: u16) -> Result<(), String> {
    for _ in 0..100 {
        if ambatune_on_port(port) == Some(true) {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Err(format!("Ambatune's server did not answer on port {port} within 10 s"))
}

fn kill_on_close_job(child: &Child) -> Result<Job, String> {
    // SAFETY: plain Win32 calls; the info struct is zero-initialised POD with the one flag set,
    // and the job handle is owned by `Job` from here on.
    unsafe {
        let job = Job(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
        if job.0.is_null() {
            return Err("CreateJobObjectW failed".into());
        }
        let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let ok = SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &info as *const _ as *const _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        );
        if ok == 0 || AssignProcessToJobObject(job.0, child.as_raw_handle() as HANDLE) == 0 {
            return Err("could not put the server in a job object".into());
        }
        Ok(job)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_port_is_bindable_and_not_ambatune() {
        let port = free_port().unwrap();
        assert_ne!(port, 0);
        assert_eq!(ambatune_on_port(port), None);
    }
}
