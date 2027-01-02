//! Own only the simulator started by this desktop, never a user's existing server.
use anyhow::{ensure, Result};
use std::{
    net::{TcpListener, TcpStream},
    process::{Child, Command, Stdio},
    time::Duration,
};
#[derive(Default)]
pub struct Session(Option<Child>, Option<airbase::SimInput>);
impl Session {
    pub fn stop(&mut self) -> Result<()> {
        if let Some(mut c) = self.0.take() {
            if c.try_wait()?.is_none() {
                #[cfg(unix)]
                {
                    // Also notify uv and the VM in our process group.
                    let _ = Command::new("/bin/kill")
                        .args(["-TERM", "--", &format!("-{}", c.id())])
                        .status();
                }
                let _ = c.kill();
                c.wait()?;
            }
        }
        self.1 = None;
        Ok(())
    }
    pub fn start(&mut self, args: &[String]) -> Result<String> {
        if let Some(c) = &mut self.0 {
            ensure!(
                c.try_wait()?.is_some(),
                "Virtual Platform を停止してから再実行してください"
            );
        }
        let addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
        let mut args = args.to_vec();
        self.1 = airbase::current_design(&mut args)?;
        let mut command = airbase::products::sim_cmd()?;
        command
            .args(args)
            .arg("--port")
            .arg(addr.port().to_string())
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        self.0 = Some(command.spawn()?);
        for _ in 0..150 {
            ensure!(
                self.0.as_mut().unwrap().try_wait()?.is_none(),
                "air-sim を起動できません。同期設定と QEMU を確認してください"
            );
            if TcpStream::connect_timeout(&addr, Duration::from_millis(80)).is_ok() {
                let url = format!("http://{addr}/");
                let _ = airbase::open_external(&url, None);
                return Ok(url);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        self.stop()?;
        anyhow::bail!("Virtual Platform の起動がタイムアウトしました")
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}
