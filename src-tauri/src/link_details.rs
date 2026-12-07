pub use nostuva_page_details::{
    DownloadOutcome, DownloadPace, FetchOutcome, PageDetails, PageError, Resource, MAX_ICON_BYTES,
    MAX_IMAGE_BYTES,
};

pub fn extract_rendered(url: &str, html: &str) -> Result<PageDetails, String> {
    nostuva_page_details::extract(&nostuva_page_details::validate_url(url)?, html)
}

pub struct PageFetchSession {
    source_url: String,
    client: nostuva_page_details::PageClient,
    cancellation: crate::links::capture::CaptureCancellation,
    media_pace: DownloadPace,
}

impl PageFetchSession {
    pub fn public_only(
        saved_url: &str,
        cancellation: &crate::links::capture::CaptureCancellation,
    ) -> Result<Self, PageError> {
        cancellation.check().map_err(|_| PageError::Cancelled)?;
        crate::links::validation::page_url(saved_url)?;
        Ok(Self {
            source_url: saved_url.into(),
            client: nostuva_page_details::client(crate::network::http::client_builder())?,
            cancellation: cancellation.clone(),
            media_pace: DownloadPace::default(),
        })
    }

    // SavedLocal routing is not enabled in production; tests use it to reach local listeners.
    #[cfg(test)]
    pub async fn for_saved_url(
        saved_url: &str,
        cancellation: &crate::links::capture::CaptureCancellation,
    ) -> Result<Self, PageError> {
        cancellation.check().map_err(|_| PageError::Cancelled)?;
        crate::links::validation::page_url(saved_url)?;
        let client = tokio::select! {
            biased;
            _ = cancellation.cancelled() => return Err(PageError::Cancelled),
            result = nostuva_page_details::saved_client(crate::network::http::client_builder(), saved_url) => result?,
        };
        cancellation.check().map_err(|_| PageError::Cancelled)?;
        Ok(Self {
            source_url: saved_url.into(),
            client,
            cancellation: cancellation.clone(),
            media_pace: DownloadPace::default(),
        })
    }

    #[cfg(test)]
    pub fn with_media_pace(mut self, pace: DownloadPace) -> Self {
        self.media_pace = pace;
        self
    }

    pub fn scope(&self) -> nostuva_page_details::NetworkScope {
        self.client.access().scope()
    }

    pub fn network_access(&self) -> &nostuva_page_details::NetworkAccess {
        self.client.access()
    }

    pub async fn fetch(&self) -> Result<FetchOutcome, PageError> {
        tokio::select! {
            biased;
            _ = self.cancellation.cancelled() => {
                self.client.close();
                Err(PageError::Cancelled)
            }
            result = nostuva_page_details::fetch(&self.client, &self.source_url) => result,
        }
    }

    pub async fn fetch_image(
        &self,
        page_url: &str,
        url: &str,
        icon: bool,
    ) -> Result<Resource, PageError> {
        tokio::select! {
            biased;
            _ = self.cancellation.cancelled() => {
                self.client.close();
                Err(PageError::Cancelled)
            }
            result = nostuva_page_details::fetch_resource(&self.client, page_url, url, if icon { MAX_ICON_BYTES } else { MAX_IMAGE_BYTES }) => result,
        }
    }

    /// Streams the saved URL into `file` through a separate client with the same network scope,
    /// bounded by `DownloadPace` instead of the page deadline.
    pub async fn download(
        &self,
        file: &mut tokio::fs::File,
        limit: u64,
    ) -> Result<DownloadOutcome, PageError> {
        let client = nostuva_page_details::media_client(
            crate::network::http::client_builder(),
            self.client.access().clone(),
        )?;
        let result = tokio::select! {
            biased;
            _ = self.cancellation.cancelled() => {
                client.close();
                Err(PageError::Cancelled)
            }
            result = nostuva_page_details::download(&client, &self.source_url, limit, self.media_pace, file) => result,
        };
        client.finish().await?;
        result
    }

    pub fn close(&self) {
        self.client.close();
    }

    pub async fn finish(self) -> Result<(), PageError> {
        self.client.finish().await
    }
}
