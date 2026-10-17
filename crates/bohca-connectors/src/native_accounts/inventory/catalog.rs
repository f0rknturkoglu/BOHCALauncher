use super::*;

pub(super) struct Product {
    pub id: String,
    pub title: String,
    pub dlc: bool,
}
#[derive(Default)]
pub(super) struct Catalog {
    pub products: BTreeMap<String, Product>,
    excluded: HashSet<String>,
}
impl Catalog {
    pub fn accept(&mut self, requested: &[String], response: &Value) -> Result<()> {
        let products = response.get("Products").and_then(Value::as_array).context(
            "Xbox Store product catalog response has no Products array; previous library retained",
        )?;
        let mut seen = HashSet::new();
        for product in products {
            let id = field(product, "/ProductId")
                .context("Xbox Store product catalog entry has no ProductId")?;
            ensure!(
                requested.contains(&id) && seen.insert(id.clone()),
                "Xbox Store product catalog returned an unexpected or duplicate ProductId; previous library retained"
            );
            let kind = field(product, "/ProductType")
                .context("Xbox Store product catalog entry has no ProductType")?;
            if !matches!(kind.as_str(), "Game" | "Durable") {
                self.excluded.insert(id);
                continue;
            }
            // Delisted/region-unavailable products can be omitted entirely or
            // have no localized title. Metadata absence is not license absence.
            let title = product
                .pointer("/LocalizedProperties/0/ProductTitle")
                .and_then(Value::as_str)
                .filter(|t| !t.trim().is_empty());
            if let Some(title) = title {
                ensure!(
                    title.len() <= 2048 && !title.chars().any(char::is_control),
                    "Xbox Store catalog title failed validation"
                );
                self.products.insert(
                    id.clone(),
                    Product {
                        id,
                        title: title.into(),
                        dlc: kind == "Durable",
                    },
                );
            }
        }
        Ok(())
    }
    pub fn missing(&self, requested: &[String]) -> Vec<String> {
        requested
            .iter()
            .filter(|id| !self.products.contains_key(*id) && !self.excluded.contains(*id))
            .cloned()
            .collect()
    }
    pub fn excluded_count(&self) -> usize {
        self.excluded.len()
    }
}
pub(super) async fn fetch(client: &Client, market: &str, ids: &[String]) -> Result<Value> {
    ensure!(
        !ids.is_empty() && ids.len() <= 20,
        "Invalid Store catalog batch size"
    );
    client
        .json(
            client
                .http
                .get("https://displaycatalog.mp.microsoft.com/v7.0/products")
                .query(&[
                    ("bigIds", ids.join(",")),
                    ("market", market.into()),
                    ("languages", "en-US".into()),
                    ("fieldsTemplate", "details".into()),
                ]),
        )
        .await
        .context("Xbox Store product catalog request failed")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn omitted_products_can_be_retried_without_losing_resolved_rows() -> Result<()> {
        let ids = vec!["9NPDN9R45JX4".into(), "9MISSING0001".into()];
        let mut catalog = Catalog::default();
        catalog.accept(&ids,&json!({"Products":[{"ProductId":ids[0],"ProductType":"Game","LocalizedProperties":[{"ProductTitle":"Fixture"}]}]}))?;
        assert_eq!(catalog.products.len(), 1);
        let retry = catalog.missing(&ids);
        assert_eq!(retry, vec![ids[1].clone()]);
        catalog.accept(&retry, &json!({"Products":[]}))?;
        assert_eq!(catalog.missing(&ids).len(), 1);
        catalog.accept(&retry,&json!({"Products":[{"ProductId":ids[1],"ProductType":"Game","LocalizedProperties":[{"ProductTitle":"Recovered fixture"}]}]}))?;
        assert!(catalog.missing(&ids).is_empty());
        assert_eq!(catalog.products.len(), 2);
        Ok(())
    }
    #[test]
    fn unlocalized_products_remain_unresolved_but_foreign_ids_and_bad_envelopes_fail() -> Result<()>
    {
        let ids = vec!["9NPDN9R45JX4".into()];
        let mut catalog = Catalog::default();
        catalog.accept(&ids,&json!({"Products":[{"ProductId":ids[0],"ProductType":"Game","LocalizedProperties":[]}]}))?;
        assert_eq!(catalog.missing(&ids), ids);
        assert!(
            catalog
                .accept(
                    &ids,
                    &json!({"Products":[{"ProductId":"9OTHER000001","ProductType":"Game"}]})
                )
                .is_err()
        );
        assert!(
            catalog
                .accept(&ids, &json!({"error":"unavailable"}))
                .is_err()
        );
        Ok(())
    }
}
