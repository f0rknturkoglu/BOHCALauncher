use super::*;
impl App {
    pub(super) fn identity_review(&mut self, ui: &mut egui::Ui) {
        ui.heading("Cross-store identity review");
        ui.label("Suggestions never merge games automatically. Source titles are compared independently of your display-title overrides.");
        ui.checkbox(
            &mut self.identity_rejected,
            "Include rejected relationships (allow reconsideration)",
        );
        if self.data.identity.truncated {
            ui.colored_label(GOLD,"Candidate limits reached. Only a bounded subset is shown; insufficient evidence is never treated as a match.");
        }
        let candidates: Vec<_> = self
            .data
            .identity
            .candidates
            .iter()
            .filter(|c| self.identity_rejected || c.decision.as_deref() != Some("rejected"))
            .collect();
        ui.small(format!(
            "{} candidates · {} indexed comparisons",
            candidates.len(),
            self.data.identity.comparisons
        ));
        egui::ScrollArea::vertical()
            .id_salt("identity-candidates")
            .max_height(160.)
            .show_rows(ui, 24., candidates.len(), |ui, range| {
                for i in range {
                    let c = candidates[i];
                    let key = (c.left.catalog_id.clone(), c.right.catalog_id.clone());
                    if ui
                        .selectable_label(
                            self.identity_selected.as_ref() == Some(&key),
                            format!(
                                "{} / {} · {} · {}",
                                c.left.title,
                                c.right.title,
                                c.confidence.label(),
                                c.decision.as_deref().unwrap_or("unreviewed")
                            ),
                        )
                        .clicked()
                    {
                        self.identity_selected = Some(key);
                        self.identity_confirm = false;
                        self.identity_keep_left = true;
                    }
                }
            });
        let selected = self
            .identity_selected
            .as_ref()
            .and_then(|pair| {
                self.data
                    .identity
                    .candidates
                    .iter()
                    .find(|c| (&c.left.catalog_id, &c.right.catalog_id) == (&pair.0, &pair.1))
            })
            .cloned();
        if let Some(c) = selected {
            egui::Frame::group(ui.style()).show(ui,|ui|{
                for r in [&c.left,&c.right] {ui.label(format!("{} · {} ID {} · Installed: {} · Owned: {} · Subscription: {}",r.title,r.source.name(),r.source_id,r.installed,if r.owned{"observed positive"}else{"unknown"},if r.subscription{"observed access"}else{"unknown"}));}
                ui.strong(c.confidence.label());
                for evidence in &c.evidence {ui.label(evidence);}
                for conflict in &c.conflicts {ui.colored_label(Color32::from_rgb(232,143,130),conflict);}
                ui.horizontal_wrapped(|ui|{ui.radio_value(&mut self.identity_keep_left,true,"Keep first canonical record");ui.radio_value(&mut self.identity_keep_left,false,"Keep second canonical record");});
                let(into,other)=if self.identity_keep_left{(&c.left.game_id,&c.right.game_id)}else{(&c.right.game_id,&c.left.game_id)};
                let kept=self.data.games.iter().find(|g|&g.id==into);let moved=self.data.games.iter().find(|g|&g.id==other);
                if let (Some(a),Some(b))=(kept,moved) {ui.label(format!("Proposed result: {} · {} source copies · {} launch profiles",a.title,a.records.len()+b.records.len(),a.profiles.len()+b.profiles.len()));}
                ui.small("Tags, favorites, profiles, catalog IDs and sessions are retained. Kept metadata/artwork wins conflicts; the other record preserves its original values in a historical container. Active sessions must finish before merging.");
                ui.checkbox(&mut self.identity_confirm,"I verified these are the same game and edition");
                ui.horizontal_wrapped(|ui|{
                    if ui.add_enabled(self.identity_confirm,egui::Button::new("Confirm same game / Merge")).clicked(){self.send(Command::Merge{into:into.clone(),other:other.clone()});self.identity_confirm=false;}
                    if ui.button("Not the same game").clicked(){self.send(Command::IdentityDecision{left:c.left.catalog_id.clone(),right:c.right.catalog_id.clone(),decision:Some("rejected".into())});self.identity_confirm=false;}
                    if ui.button("Review later").clicked(){self.send(Command::IdentityDecision{left:c.left.catalog_id.clone(),right:c.right.catalog_id.clone(),decision:Some("later".into())});self.identity_selected=None;}
                    if c.decision.is_some()&&ui.button("Reconsider / clear decision").clicked(){self.send(Command::IdentityDecision{left:c.left.catalog_id.clone(),right:c.right.catalog_id.clone(),decision:None});}
                });
            });
        }
    }
}
