/// Why a plan cannot set `web_routes.reserved_literals`, if it cannot. `exact check web` and the web build both ask.
pub fn reserved_literals_refusal(plan: &exact_plan::Plan) -> Option<&'static str> {
    let refused = !plan.route_params.is_empty()
        || !plan.redirects.is_empty()
        || plan
            .routes
            .iter()
            .any(|r| plan.route_static_pages(r).is_some());
    refused.then_some(
        "web_routes.reserved_literals requires routes without typed parameters, redirects or static pages",
    )
}
