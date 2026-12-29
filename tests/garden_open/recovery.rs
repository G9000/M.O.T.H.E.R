use super::*;

impl Fixture {
    fn recovery(&self, action: &str) -> Value {
        let result = self.run(self.cli().args(["recovery", action]));
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        serde_json::from_slice(&result.stdout).unwrap()
    }

    pub(super) fn stop_recovery(&self) {
        if self.endpoint.with_file_name("supervisor.lock").exists() {
            assert_eq!(self.recovery("stop")["running"], false);
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        if self.endpoint.with_file_name("supervisor.lock").exists() {
            let _ = self.cli().args(["recovery", "stop"]).output();
            if let Ok(Some(info)) = mother::service::LocalService::running_info(&self.endpoint)
                && info.workspace_id == self.workspace
                && info.generation == self.generation
                && let Ok(id) = std::fs::read_to_string(self.endpoint.with_file_name("owner.pid"))
                && let Ok(pid) = id.parse::<u32>()
                && pid > 0
            {
                drop(DetachedOwner(pid));
            }
        }
    }
}

#[track_caller]
fn wait_for(mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + LAUNCH_WAIT;
    while !check() {
        assert!(Instant::now() < deadline, "timed out waiting for recovery");
        thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn default_open_recovers_the_owner_and_preserves_pause() {
    let f = Fixture::new();
    f.provision(true);
    let launched = f.launch();
    let first = detached_owner(&launched.stdout).expect("first owner");
    let original = f.descriptor();
    assert_eq!(
        f.recovery("status")["running"],
        true,
        "{}",
        String::from_utf8_lossy(&launched.stderr)
    );
    let report = f.endpoint.with_file_name("supervisor-status.json");
    wait_for(|| {
        read_json(&report, 16_384).is_ok_and(|s| {
            s["status"]["owner"]["pid"] == first.0 && s["status"]["watchdog"] == "healthy"
        })
    });
    let prior_pid = first.0;
    drop(first);
    wait_for(|| {
        read_json(&f.endpoint, 16_384).is_ok_and(|s| s["serviceId"] != original["serviceId"])
    });
    let pid = f.endpoint.with_file_name("owner.pid");
    let mut second = None;
    wait_for(|| {
        let Ok(s) = read_json(&report, 16_384) else {
            return false;
        };
        let Ok(p) = std::fs::read_to_string(&pid) else {
            return false;
        };
        let Ok(p) = p.trim().parse::<u32>() else {
            return false;
        };
        if p != prior_pid
            && s["status"]["owner"]["pid"] == p
            && s["status"]["owner"]["detail"] == "ready"
            && s["status"]["watchdog"] == "healthy"
        {
            second = Some(DetachedOwner(p));
        }
        second.is_some()
    });
    assert_ne!(f.descriptor()["serviceId"], original["serviceId"]);
    assert_eq!(f.descriptor()["workspaceId"], f.workspace);
    assert_eq!(f.descriptor()["generation"], f.generation);
    assert_explorer_responds(&live_url(f.launch()));
    assert_eq!(f.recovery("pause")["paused"], true);
    f.stop_recovery();
    drop(second);
    wait_for(|| {
        matches!(
            mother::service::LocalService::running_info(&f.endpoint),
            Ok(None)
        )
    });
    let reopened = f.launch();
    assert!(
        reopened.status.success(),
        "{}",
        String::from_utf8_lossy(&reopened.stderr)
    );
    let _third = detached_owner(&reopened.stdout).expect("manual reopen during maintenance");
    let paused = f.recovery("status");
    assert_eq!(paused["paused"], true);
    assert_eq!(paused["running"], false);
    assert_eq!(f.recovery("resume")["running"], true);
    f.stop_recovery();
}

#[test]
fn explicit_opt_out_does_not_create_a_watcher() {
    let f = Fixture::new();
    f.provision(true);
    let result = f.run(f.cli().args(["open", "--no-open", "--no-recovery"]));
    let _owner = detached_owner(&result.stdout).expect("manual launch");
    assert_explorer_responds(&live_url(result));
    assert!(!f.endpoint.with_file_name("supervisor.lock").exists());
    assert!(!f.endpoint.with_file_name("supervisor.paused").exists());
}

#[test]
fn reopening_a_foreground_owner_never_adopts_it() {
    let f = Fixture::new();
    f.provision(true);
    let _owner = f.start_owner(true);
    assert_explorer_responds(&live_url(f.launch()));
    assert!(!f.endpoint.with_file_name("supervisor.lock").exists());
}

#[test]
fn sign_in_honors_maintenance_and_never_drops_a_recall_policy() {
    let f = Fixture::new();
    f.provision(true);
    let policy = f.home.path().join("private recall.json");
    let data = serde_json::json!({
        "version": 1, "workspaceId": f.workspace, "profiles": [{"name": "work", "pins": []}]
    })
    .to_string();
    std::fs::write(&policy, &data).unwrap();
    let launched = f.run(
        f.cli()
            .args(["open", "--no-open", "--recall-profiles"])
            .arg(&policy),
    );
    let old = detached_owner(&launched.stdout).expect("owner started with policy");
    assert!(!f.endpoint.with_file_name("startup.configured").exists());
    let original = f.descriptor();
    f.stop_recovery();
    drop(old);
    wait_for(|| {
        matches!(
            mother::service::LocalService::running_info(&f.endpoint),
            Ok(None)
        )
    });
    std::fs::remove_file(&policy).unwrap();
    let signin = || {
        let result = f.run(f.cli().args(["recovery", "sign-in"]));
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
        assert!(
            result.stdout.is_empty(),
            "sign-in must not print a private URL"
        );
    };
    signin();
    let report = f.endpoint.with_file_name("supervisor-status.json");
    wait_for(|| {
        read_json(&report, 16_384).is_ok_and(|s| s["status"]["event"] == "garden-restart-failed")
    });
    assert!(matches!(
        mother::service::LocalService::running_info(&f.endpoint),
        Ok(None)
    ));
    std::fs::write(&policy, data).unwrap();
    wait_for(|| {
        read_json(&report, 16_384).is_ok_and(|s| s["status"]["owner"]["detail"] == "ready")
    });
    let new_pid = std::fs::read_to_string(f.endpoint.with_file_name("owner.pid")).unwrap();
    let _owner = DetachedOwner(new_pid.trim().parse().unwrap());
    assert_ne!(f.descriptor()["serviceId"], original["serviceId"]);
    assert_eq!(f.descriptor()["workspaceId"], f.workspace);
    assert_eq!(f.descriptor()["generation"], f.generation);
    let viewer = f.endpoint.with_added_extension(format!(
        "{}.viewer",
        f.descriptor()["serviceId"].as_str().unwrap()
    ));
    assert!(!viewer.exists());
    assert_eq!(f.recovery("pause")["paused"], true);
    f.stop_recovery();
    signin();
    assert_eq!(f.recovery("status")["running"], false);
}

#[test]
fn a_failed_resume_keeps_the_maintenance_pause() {
    let f = Fixture::new();
    f.provision(true);
    let result = f.run(f.cli().args(["open", "--no-open", "--no-recovery"]));
    let _owner = detached_owner(&result.stdout).expect("manual launch");
    assert_eq!(f.recovery("pause")["paused"], true);
    assert!(!f.run(f.cli().args(["recovery", "resume"])).status.success());
    assert_eq!(f.recovery("status")["paused"], true);
}
