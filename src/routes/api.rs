use laravel::prelude::Router;

use crate::http::handlers::{jats, oai, pubmed};

pub fn routes(route: &mut Router) {
    route.get("/oai", oai::index);
    route.get("/oai/jats.xsd", jats::harvest_schema);
    route.get("/jats/publications/{publication}", jats::show);
    route.get("/jats/publications/{publication}/download", jats::download);
    route.get("/jats/issue/{issue}", jats::issue);
    route.post("/jats/batch", jats::batch);
    route.get("/pubmed/publications/{publication}", pubmed::show);
    route.get("/pubmed/publications/{publication}/download", pubmed::download);
    route.get("/pubmed/issue/{issue}", pubmed::issue);
    route.post("/pubmed/batch", pubmed::batch);
}
