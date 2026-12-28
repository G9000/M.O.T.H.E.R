//! Bind hours to the named business and its merchandise. A seller and a
//! nearby time are insufficient without a statement about that business.
use super::{
    Claim, Field, Owner, SENTENCE_END, Subject,
    account::{self, Statement},
    calendar, detail,
    phrasing::{prefix, suffix, without_article},
    qualified, schedule,
};
use unicode_script::{Script, UnicodeScript};

#[cfg(test)]
mod tests;
mod thai;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Stall,
    Shop,
}

#[derive(Clone, Copy)]
pub(super) struct Shop<'a> {
    kind: Kind,
    product: &'static str,
    word: &'a str,
}

fn strip_article(s: &str) -> &str {
    without_article(s.strip_prefix("the ").unwrap_or(s))
}

impl<'a> Shop<'a> {
    pub(super) fn parse(text: &'a str) -> Option<Self> {
        // A known business type takes precedence over a possible split.
        if super::term_row(super::TERMS, text).is_some() {
            return None;
        }
        let text = strip_article(text);
        for (kind, before, after) in [
            (
                Kind::Stall,
                "puesto de |stand de |étal de |banca de |barraca de |gerai |warung |แผงลอย|แผง|ซุ้ม",
                " stall| stand|marktstand|stand|屋台|摊位|攤位| 노점",
            ),
            (
                Kind::Shop,
                "tienda de |boutique de |magasin de |loja de |kedai |ร้านค้า|ร้าน",
                " shop| store|laden|geschäft|店|商店| 가게",
            ),
        ] {
            if let Some(word) = prefix(text, before).or_else(|| suffix(text, after))
                && !word.is_empty()
                && let Some(product) = super::vocabulary::lookup(match text {
                    // In this compound the merchandise is ice cream. Keep
                    // standalone "Eis" ambiguous between ice and ice cream.
                    "eisstand" => "speiseeis",
                    _ => word,
                })
                .or_else(|| thai::product(word))
            {
                return Some(Self {
                    kind,
                    product,
                    word,
                });
            }
        }
        None
    }

    pub(super) fn locate(
        self,
        field: Field,
        requested: &Subject<'_>,
        local: &str,
        topic: &str,
        title: &str,
        body: &str,
    ) -> Option<Claim> {
        let business = Shop::parse(topic)?;
        if self.product != business.product {
            return Some(Claim::Review("missing_topic"));
        }
        // ร้าน is also the counter of a market vendor. For that sense,
        // require the sales clause rather than generic shop hours.
        let vendor = topic.strip_prefix("ร้าน") == Some(business.word);
        let market_only = self.kind == Kind::Stall && vendor;
        if self.kind != business.kind && !market_only {
            return Some(Claim::Review("missing_topic"));
        }
        let spelling = requested.with_title(local, title);
        Some(account::named(requested, local, spelling, |name| {
            let body = if vendor {
                thai::without_order_note(body, name).unwrap_or(body)
            } else {
                body
            };
            account::inspect(body, clauses, |text| {
                let seller = text.strip_prefix(name);
                // A complete sales clause also handles Portuguese "no mercado".
                if seller.is_some_and(|s| business.sells_at_market(s)) {
                    return Statement::Introduces;
                }
                let reference = if market_only {
                    text.strip_prefix("ร้าน")
                } else {
                    business.reference(text)
                };
                let own = detail(text, Owner::Named(name), topic);
                if (seller.is_some() || reference.is_some() || own.is_some()) && qualified(text) {
                    Statement::Disputed
                } else if !market_only && own.is_some_and(|s| schedule::hours(s, field)) {
                    Statement::Direct(field.label())
                } else if reference.is_some_and(|s| schedule::hours(s, field)) {
                    Statement::Refers(field.label())
                } else if own.is_some() {
                    Statement::Disputed
                } else {
                    Statement::Other
                }
            })
        }))
    }

    fn reference(self, text: &str) -> Option<&str> {
        let kinds = match self.kind {
            Kind::Stall => {
                "stall|stand|puesto|étal|banca|barraca|marktstand|gerai|warung|屋台|摊位|攤位|노점|แผงลอย|แผง|ซุ้ม"
            }
            Kind::Shop => {
                "shop|store|tienda|boutique|magasin|loja|laden|geschäft|kedai|商店|店|가게|ร้านค้า|ร้าน"
            }
        };
        prefix(strip_article(text), kinds)
    }

    fn sells_at_market(self, rest: &str) -> bool {
        let object = self.word;
        if let Some(tail) = prefix(
            rest,
            " sells | vende | vend de la | vend du | vend des | verkauft | menjual |ขาย",
        )
        .and_then(|s| s.strip_prefix(object))
        {
            if let Some(when) = prefix(
                tail,
                " at the market| at the farmers' market| at the farmers’ market| en el mercado| au marché| auf dem markt| no mercado| di pasar",
            ) {
                return when.is_empty() || calendar::recurrence(when);
            }
            if let Some(place) = tail.strip_prefix("ที่ตลาด") {
                let (name, when) = place.split_at(place.find("ทุก").unwrap_or(place.len()));
                return name.chars().count() <= 32
                    && name.chars().all(|c| c.script() == Script::Thai)
                    && !qualified(name)
                    && !["และ", "แต่", "ขาย", "เปิด", "ปิด", "ของ", "ที่", "วัน"]
                        .iter()
                        .any(|s| name.contains(s))
                    && (when.is_empty() || calendar::recurrence(when));
            }
        }
        [
            ("は|が", "市場で", "を売っています|を売ります"),
            ("", "在市场卖|在市場賣|在市场出售|在市場出售", ""),
            (
                "은 |는 ",
                "시장에서 ",
                "을 판다|를 판다|을 팝니다|를 팝니다",
            ),
        ]
        .into_iter()
        .any(|(lead, venues, end)| {
            let Some(sentence) = prefix(rest, lead).and_then(|s| suffix(s, end)) else {
                return false;
            };
            venues.split('|').any(|venue| {
                sentence.split_once(venue).is_some_and(|(when, goods)| {
                    goods == object && (when.is_empty() || calendar::recurrence(when.trim_end()))
                })
            })
        })
    }
}

fn clauses(story: &str) -> impl Iterator<Item = &str> {
    // Thai sentences commonly use whitespace between complete clauses.
    let mut prior = None;
    let mut start = 0;
    story.char_indices().filter_map(move |(at, c)| {
        let end = at + c.len_utf8();
        let stop = SENTENCE_END.contains(&c)
            || (c.is_whitespace()
                && prior == Some(Script::Thai)
                && story[end..].starts_with(|next: char| next.script() == Script::Thai));
        prior = Some(c.script());
        if stop || end == story.len() {
            Some(&story[std::mem::replace(&mut start, end)..end])
        } else {
            None
        }
    })
}
