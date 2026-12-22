use axum::{
    extract::{ConnectInfo, FromRequestParts},
    http::{Extensions, HeaderMap, request::Parts},
};
use std::{
    convert::Infallible,
    net::{IpAddr, Ipv6Addr, SocketAddr},
};

/// Address of whoever makes the request, if known.
///
/// `X-Forwarded-For` only counts when the request comes from a proxy on this
/// same computer: anyone else could write whatever they want in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientIp(pub Option<IpAddr>);

impl ClientIp {
    pub(crate) fn find(headers: &HeaderMap, extensions: &Extensions) -> Self {
        let peer = extensions.get::<ConnectInfo<SocketAddr>>();
        let peer = peer.map(|ConnectInfo(address)| address.ip().to_canonical());
        // The proxy adds the address it sees at the end.
        let forwarded = || {
            let value = headers.get_all("x-forwarded-for").iter().next_back()?;
            let last = value.to_str().ok()?.rsplit(',').next()?;
            let last = last.trim();
            // IIS can add the port.
            let with_port = || last.parse().ok().map(|address: SocketAddr| address.ip());
            last.parse()
                .ok()
                .or_else(with_port)
                .map(|ip: IpAddr| ip.to_canonical())
        };
        Self(peer.map(|ip| {
            if ip.is_loopback() {
                forwarded().unwrap_or(ip)
            } else {
                ip
            }
        }))
    }

    /// Text to count attempts by. With IPv6 a single person has a whole /64
    /// network, so it is shared by all its addresses.
    pub fn key(self) -> String {
        match self.0 {
            Some(IpAddr::V6(ip)) => {
                let network = ip.to_bits() >> 64 << 64;
                format!("{}/64", Ipv6Addr::from_bits(network))
            }
            Some(ip) => ip.to_string(),
            None => "unknown".into(),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for ClientIp {
    type Rejection = Infallible;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self::find(&parts.headers, &parts.extensions))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_trusts_a_local_proxy() {
        let cases = [
            ("127.0.0.1:1", Some("203.0.113.7"), "203.0.113.7"),
            // The first ones were written by whoever made the request.
            ("127.0.0.1:1", Some("1.1.1.1, 203.0.113.7"), "203.0.113.7"),
            ("[::1]:1", Some("::ffff:203.0.113.7"), "203.0.113.7"),
            ("127.0.0.1:1", Some("203.0.113.7:50000"), "203.0.113.7"),
            (
                "127.0.0.1:1",
                Some("[2001:db8:1:2::3]:50000"),
                "2001:db8:1:2::/64",
            ),
            ("127.0.0.1:1", Some("nonsense"), "127.0.0.1"),
            ("127.0.0.1:1", None, "127.0.0.1"),
            ("198.51.100.2:1", Some("203.0.113.7"), "198.51.100.2"),
            (
                "127.0.0.1:1",
                Some("2001:db8:1:2:3:4:5:6"),
                "2001:db8:1:2::/64",
            ),
        ];
        for (peer, forwarded, expected) in cases {
            let (mut headers, mut extensions) = (HeaderMap::new(), Extensions::new());
            extensions.insert(ConnectInfo(peer.parse::<SocketAddr>().unwrap()));
            if let Some(value) = forwarded {
                headers.insert("x-forwarded-for", value.parse().unwrap());
            }
            assert_eq!(
                ClientIp::find(&headers, &extensions).key(),
                expected,
                "{peer} {forwarded:?}"
            );
        }
        assert_eq!(
            ClientIp::find(&HeaderMap::new(), &Extensions::new()).key(),
            "unknown"
        );
    }
}
