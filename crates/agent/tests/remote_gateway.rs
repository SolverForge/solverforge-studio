//! Opt-in check against a disposable Hermes owner. Never contacts an existing
//! gateway, uses the user's profile, or submits a model turn.
#[cfg(target_os = "linux")]
#[test]
#[ignore = "make acceptance-gateway: requires the Hermes CLI and a LAN address"]
fn native_password_exchange_with_hermes() {
    exercise_sign_in(false);
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "make acceptance-gateway: requires a private unlocked Secret Service and the Hermes CLI"]
fn remember_verified_token_across_restart() {
    assert_eq!(
        std::env::var("STUDIO_TEST_PRIVATE_WALLET").as_deref(),
        Ok("1")
    );
    if let Ok(origin) = std::env::var("STUDIO_TEST_ORIGIN") {
        let address = studio_agent::GatewayAddress::parse(&origin).unwrap();
        let profile = std::env::var("STUDIO_TEST_PROFILE").unwrap();
        let (_, session) = studio_agent::SignIn::restore(address, profile.clone()).unwrap();
        assert_eq!(session.endpoint.profile_id, profile);
        assert_eq!(
            session.endpoint.instance_id,
            std::env::var("STUDIO_TEST_INSTANCE").unwrap()
        );
        return;
    }
    exercise_sign_in(true);
}

#[cfg(target_os = "linux")]
fn exercise_sign_in(remember: bool) {
    use std::{
        net::TcpListener,
        process::{Child, Command, Stdio},
        time::{Duration, Instant},
    };
    use studio_agent::{GatewayAddress, auth::Provider};
    struct Owner(Child, std::path::PathBuf);
    impl Drop for Owner {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let route = Command::new("ip")
        .args(["-4", "route", "get", "1.1.1.1"])
        .output()
        .unwrap();
    let route = String::from_utf8(route.stdout).unwrap();
    let ip = route
        .split_once(" src ")
        .unwrap()
        .1
        .split_whitespace()
        .next()
        .unwrap();
    let addr = TcpListener::bind((ip, 0)).unwrap().local_addr().unwrap();
    let root = std::env::temp_dir().join(format!("a{:016x}", rand::random::<u64>()));
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .mode(0o700)
        .create(&root)
        .unwrap();
    let home = root.join(".hermes");
    std::fs::create_dir(&home).unwrap();
    std::fs::write(home.join("config.yaml"), "webapp:\n  enabled: true\n").unwrap();
    let password = format!("{:032x}", rand::random::<u128>());
    let cli = std::env::var_os("HERMES_CLI").unwrap_or_else(|| "hermes".into());
    let isolated = || {
        let mut command = Command::new(&cli);
        command
            .env_clear()
            .envs(
                std::env::var_os("HERMES_INSTALL_STATE_DIR")
                    .map(|dir| ("HERMES_INSTALL_STATE_DIR", dir)),
            )
            .envs(std::env::var_os("HERMES_TEST_SITE_PACKAGES").map(|dir| ("PYTHONPATH", dir)))
            .env("TMPDIR", &root)
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", &root)
            .env("HERMES_HOME", &home)
            .current_dir(&root);
        command
    };
    let probe = isolated();
    let wrong = isolated();
    let child = isolated()
        .env("HERMES_DASHBOARD_BASIC_AUTH_USERNAME", "studio-test")
        .env("HERMES_DASHBOARD_BASIC_AUTH_PASSWORD", &password)
        .env(
            "HERMES_DASHBOARD_BASIC_AUTH_SECRET",
            format!("{:064x}", rand::random::<u128>()),
        )
        .args([
            "gateway",
            "run",
            "--no-supervise",
            "--listen",
            &addr.to_string(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut owner = Owner(child, root);
    let gateway = GatewayAddress::parse(&format!("http://{addr}")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert_eq!(owner.0.try_wait().unwrap(), None, "scratch Hermes stopped");
        match gateway.providers() {
            Ok(providers) => {
                assert!(providers.contains(&Provider::Password("basic".into())));
                break;
            }
            Err(e) if Instant::now() >= deadline => panic!("scratch gateway: {e}"),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
    let invalid = studio_agent::Credential::new("invalid&token=other".into()).unwrap();
    assert!(matches!(
        studio_agent::SignIn::verify(gateway.clone(), invalid),
        Err(studio_agent::AgentError::SignIn)
    ));
    let credential = gateway
        .password_login("basic", "studio-test", &password)
        .unwrap();
    let (login, session) = studio_agent::SignIn::verify(gateway.clone(), credential).unwrap();
    assert!(
        session
            .endpoint
            .profile_id
            .starts_with(home.to_str().unwrap()),
        "unexpected profile"
    );
    assert!(!session.endpoint.instance_id.is_empty());
    let endpoint = session.endpoint.clone();
    let mut different = endpoint.clone();
    different.instance_id.push_str("-other");
    assert!(!studio_agent::attach::matches_running_owner(
        wrong, &different
    ));
    assert!(studio_agent::attach::matches_running_owner(
        probe, &endpoint
    ));
    drop(session);
    assert_eq!(login.reconnect().unwrap().endpoint, endpoint);
    if remember {
        use studio_agent::{AgentError, SignIn};
        let profile = login.profile().to_owned();
        let absent = |address, owner| {
            assert!(matches!(
                SignIn::restore(address, owner),
                Err(AgentError::SignIn)
            ))
        };
        absent(gateway.clone(), profile.clone());
        login.remember().unwrap();
        drop(login);
        absent(gateway.clone(), format!("{profile}-other"));
        absent(
            GatewayAddress::parse(&format!("https://{addr}")).unwrap(),
            profile.clone(),
        );
        let restored = Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "remember_verified_token_across_restart",
            ])
            .env("STUDIO_TEST_ORIGIN", gateway.origin())
            .env("STUDIO_TEST_PROFILE", &profile)
            .env("STUDIO_TEST_INSTANCE", endpoint.instance_id)
            .status();
        SignIn::forget(&gateway, &profile).unwrap();
        assert!(restored.unwrap().success());
        absent(gateway, profile);
    }
}
