use laravel::prelude::Router;

use crate::http::handlers::{jats, oai, paypal_checkout, pubmed, stripe_webhook, sushi};

pub fn routes(route: &mut Router) {
    route.post("/webhooks/stripe", stripe_webhook::store);
    route.post("/webhooks/paypal", paypal_checkout::webhook);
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
    route.get("/sushi/status", sushi::status);
    route.get("/sushi/r51/status", sushi::status);
    route.get("/sushi/r51/members", sushi::members);
    route.get("/sushi/r51/reports", sushi::reports);
    route.get("/sushi/r51/reports/{report}", sushi::show);
}
