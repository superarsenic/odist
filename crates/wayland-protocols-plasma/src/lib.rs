#![cfg(any(target_os = "linux", target_os = "freebsd"))]

pub mod blur {
    #[allow(
        clippy::all,
        clippy::unwrap_used,
        clippy::expect_used,
        dead_code,
        non_camel_case_types,
        non_upper_case_globals,
        unused_imports,
        unused_variables
    )]
    pub mod client {
        use wayland_client;
        use wayland_client::protocol::*;

        pub mod __interfaces {
            use wayland_client::protocol::__interfaces::*;
            wayland_scanner::generate_interfaces!("./src/blur.xml");
        }
        use self::__interfaces::*;

        wayland_scanner::generate_client_code!("./src/blur.xml");
    }
}

#[cfg(test)]
mod tests {
    use crate::blur::client::org_kde_kwin_blur::OrgKdeKwinBlur;
    use crate::blur::client::org_kde_kwin_blur_manager::OrgKdeKwinBlurManager;
    use wayland_client::Proxy;

    fn requests<P: Proxy>() -> Vec<(&'static str, usize, bool)> {
        let requests = P::interface().requests.iter();
        requests
            .map(|request| (request.name, request.signature.len(), request.is_destructor))
            .collect()
    }

    #[test]
    fn the_requests_have_the_order_that_kwin_expects() {
        assert_eq!(
            OrgKdeKwinBlurManager::interface().name,
            "org_kde_kwin_blur_manager"
        );
        assert_eq!(
            requests::<OrgKdeKwinBlurManager>(),
            [("create", 2, false), ("unset", 1, false)]
        );
        assert_eq!(OrgKdeKwinBlur::interface().name, "org_kde_kwin_blur");
        assert_eq!(
            requests::<OrgKdeKwinBlur>(),
            [
                ("commit", 0, false),
                ("set_region", 1, false),
                ("release", 0, true)
            ]
        );
    }
}
