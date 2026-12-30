// Local lifecycle control. A worker owns exactly one accepted connection.
use revia_core::server::{
    serve_once, HttpHandler, HttpLimits, HttpRequest, HttpResponse, HttpRoute, HttpRouter,
    ServerCancellation, ServerError,
};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{sync_channel, Receiver, SyncSender};
use std::thread;
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(5);
struct Worker {
    hold: Option<(SyncSender<()>, Receiver<()>)>,
    fail: bool,
}

impl HttpHandler for Worker {
    fn handle(&mut self, route: &str, _: &HttpRequest) -> Result<HttpResponse, ServerError> {
        assert_eq!(route, "health");
        if let Some((ready, resume)) = self.hold.take() {
            ready.send(()).unwrap();
            resume.recv_timeout(LIMIT).unwrap();
        }
        if self.fail {
            return Err(ServerError::InvalidRequest);
        }
        Ok(HttpResponse::new(200, Default::default(), b"ok".to_vec()))
    }
}

fn request(
    listener: &TcpListener,
    mut worker: Worker,
    cancel: ServerCancellation,
) -> thread::JoinHandle<Result<(), ServerError>> {
    let server = listener.try_clone().unwrap();
    let mut client = TcpStream::connect_timeout(&listener.local_addr().unwrap(), LIMIT).unwrap();
    client.set_read_timeout(Some(LIMIT)).unwrap();
    client
        .write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nContent-Length: 0\r\n\r\n")
        .unwrap();
    thread::spawn(move || {
        let limits = HttpLimits::new(4096, 128, 256).unwrap();
        let router =
            HttpRouter::new(vec![HttpRoute::new("GET", "/health", "health").unwrap()]).unwrap();
        let result = serve_once(&server, &router, &mut worker, &limits, &cancel);
        let mut bytes = Vec::new();
        client.read_to_end(&mut bytes).unwrap();
        if result.is_err() {
            assert!(bytes.is_empty());
        }
        let receipt = result?;
        assert_eq!(receipt.route_id, "health");
        assert_eq!(receipt.status, 200);
        assert!(bytes.ends_with(b"\r\n\r\nok"));
        Ok(())
    })
}

#[test]
fn cancellation_and_failure_preserve_sibling_and_fresh_request() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let complete = || {
        request(
            &listener,
            Worker {
                hold: None,
                fail: false,
            },
            ServerCancellation::new(),
        )
        .join()
        .unwrap()
        .unwrap()
    };
    for _ in 0..5 {
        let (ready, entered) = sync_channel(1);
        let (resume, held) = sync_channel(1);
        let cancellation = ServerCancellation::new();
        let active = request(
            &listener,
            Worker {
                hold: Some((ready, held)),
                fail: false,
            },
            cancellation.clone(),
        );
        entered.recv_timeout(LIMIT).unwrap();
        cancellation.cancel();
        complete();
        resume.send(()).unwrap();
        assert!(matches!(
            active.join().unwrap(),
            Err(ServerError::Cancelled)
        ));
        complete();
        let failed = request(
            &listener,
            Worker {
                hold: None,
                fail: true,
            },
            ServerCancellation::new(),
        );
        assert!(matches!(
            failed.join().unwrap(),
            Err(ServerError::InvalidRequest)
        ));
        complete();
    }
}
