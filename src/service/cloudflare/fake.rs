//! A transport for tests. Clones share their records, so a test keeps one and hands the other to the provider.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use http::{HeaderMap, Method, Request, Response};

use super::{Transport, TransportError};

/// A request as the provider handed it to the transport, with the token it was to be authorized with.
#[derive(Debug)]
pub struct SentRequest {
    pub token: String,
    pub method: Method,
    pub uri: String,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl SentRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(|value| value.to_str().unwrap())
    }

    pub fn json(&self) -> serde_json::Value {
        serde_json::from_slice(&self.body).unwrap()
    }
}

/// What the transport hands back for one request.
type Reply = Result<Response<Vec<u8>>, TransportError>;

#[derive(Clone, Default)]
pub struct FakeTransport {
    tokens: Rc<RefCell<Vec<String>>>,
    requests: Rc<RefCell<Vec<SentRequest>>>,
    replies: Rc<RefCell<VecDeque<Reply>>>,
}

impl FakeTransport {
    pub fn registered_tokens(&self) -> Vec<String> {
        self.tokens.borrow().clone()
    }

    /// Answer the next request with `status` and `body`.
    pub fn respond(&self, status: u16, body: &serde_json::Value) {
        let response = Response::builder()
            .status(status)
            .body(serde_json::to_vec(body).unwrap())
            .unwrap();
        self.replies.borrow_mut().push_back(Ok(response));
    }

    /// Fail the next request without an answer.
    pub fn fail(&self, error: TransportError) {
        self.replies.borrow_mut().push_back(Err(error));
    }

    pub fn requests(&self) -> std::cell::Ref<'_, Vec<SentRequest>> {
        self.requests.borrow()
    }
}

impl Transport for FakeTransport {
    type Token = String;

    fn register(&self, api_token: String) -> Result<Self::Token, String> {
        self.tokens.borrow_mut().push(api_token.clone());
        Ok(api_token)
    }

    fn send(&self, token: &Self::Token, request: Request<Vec<u8>>) -> Reply {
        let (parts, body) = request.into_parts();
        self.requests.borrow_mut().push(SentRequest {
            token: token.clone(),
            method: parts.method,
            uri: parts.uri.to_string(),
            headers: parts.headers,
            body,
        });
        self.replies
            .borrow_mut()
            .pop_front()
            .expect("the test queues a response for every request it expects")
    }
}
