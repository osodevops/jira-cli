use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum AuthMethod {
    #[default]
    Token,
    Basic,
    #[serde(rename = "oauth", alias = "o-auth")]
    OAuth,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Profile {
    pub site: String,
    #[serde(default)]
    pub auth_method: AuthMethod,
    pub email: Option<String>,
    pub cloud_id: Option<String>,
    pub site_url: Option<String>,
    pub oauth_client_id: Option<String>,
    pub default_project: Option<String>,
    pub default_board: Option<u64>,
    pub default_sprint_strategy: Option<String>,
    pub scopes: Option<Vec<String>>,
}

impl Profile {
    pub fn site_from_env_or_profile(&self, override_site: Option<&str>) -> Option<String> {
        override_site
            .map(ToOwned::to_owned)
            .or_else(|| std::env::var("JIRA_SITE").ok())
            .or_else(|| {
                if self.site.is_empty() {
                    None
                } else {
                    Some(self.site.clone())
                }
            })
    }
}
