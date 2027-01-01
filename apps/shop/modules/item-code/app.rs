use exact_app::Error;
use exact_types::NormalizeItemCodeOptions;

#[derive(Default)]
struct ItemCode;

exact_app::export!(ItemCode: normalizeItemCode);

impl ItemCode {
    async fn normalize_item_code(&self, args: NormalizeItemCodeOptions) -> Result<String, Error> {
        Ok(args.value.trim().to_ascii_uppercase())
    }
}
