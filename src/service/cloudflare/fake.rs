//! A transport for tests. Clones share their records, so a test keeps one and hands the other to the provider.

use std::cell::RefCell;
use std::rc::Rc;

use super::Transport;

#[derive(Clone, Default)]
pub struct FakeTransport {
    tokens: Rc<RefCell<Vec<String>>>,
}

impl FakeTransport {
    pub fn registered_tokens(&self) -> Vec<String> {
        self.tokens.borrow().clone()
    }
}

impl Transport for FakeTransport {
    type Token = String;

    fn register(&self, api_token: String) -> Result<Self::Token, String> {
        self.tokens.borrow_mut().push(api_token.clone());
        Ok(api_token)
    }
}
