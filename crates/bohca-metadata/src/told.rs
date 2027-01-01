//! Every request of BOHCA goes out through here, so that the list in the settings has them all.
use reqwest::{RequestBuilder, Response};

pub trait Told {
    /// Sends it, and notes where to.
    fn send_told(self) -> impl Future<Output = reqwest::Result<Response>> + Send;
}

impl Told for RequestBuilder {
    async fn send_told(self) -> reqwest::Result<Response> {
        let (client, request) = self.build_split();
        let request = request?;
        let url = request.url();
        bohca_core::requests::note(
            request.method().as_str(),
            url.host_str().unwrap_or_default(),
            url.path(),
        );
        client.execute(request).await
    }
}
