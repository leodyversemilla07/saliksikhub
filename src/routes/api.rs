use laravel::prelude::Router;

use crate::http::handlers::{oai, pubmed};

pub fn routes(route: &mut Router) {
    route.get("/oai", oai::index);
    route.get("/pubmed/publications/{publication}", pubmed::show);
    route.get("/pubmed/publications/{publication}/download", pubmed::download);
    route.get("/pubmed/issue/{issue}", pubmed::issue);
    route.post("/pubmed/batch", pubmed::batch);
}
