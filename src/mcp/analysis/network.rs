use laravel::db;
use rmcp::schemars::{self, JsonSchema};
use serde::Serialize;

use super::SAMPLE_SIZE;

const MAX_PEERS: usize = 20;

#[derive(Serialize, JsonSchema)]
pub struct SupplierNetwork {
    supplier: String,
    agency_count: u64,
    /// Up to 100 distinct agency names for the requested supplier.
    agencies_served: Vec<String>,
    peers: Vec<Peer>,
    has_more_peers: bool,
    caveat: &'static str,
}

#[derive(Serialize, JsonSchema)]
struct Peer {
    supplier: String,
    shared_agencies: u64,
    /// One example award per supplier at each of up to five shared agencies.
    sample: Vec<Overlap>,
}

#[derive(Serialize, JsonSchema)]
struct Overlap {
    agency: String,
    subject_award: Reference,
    peer_award: Reference,
}

#[derive(Serialize, JsonSchema)]
struct Reference {
    ref_no: String,
    url: Option<String>,
    scraped_at: String,
}

#[derive(db::FromRow)]
struct Match {
    is_subject: bool,
    supplier: String,
    agency_count: u64,
    agency: String,
    subject_ref: String,
    subject_url: Option<String>,
    subject_scraped_at: String,
    ref_no: String,
    url: Option<String>,
    scraped_at: String,
}

pub async fn lookup(name: &str) -> laravel::Result<SupplierNetwork> {
    // Pick one award per supplier/agency before joining. Repeated awards must not
    // multiply the overlap, and sampling must never reduce the reported counts.
    let sample_size = SAMPLE_SIZE as i64;
    let group_limit = (MAX_PEERS + 2) as i64; // subject and one extra peer
    let rows = db::query!(
        "WITH served AS (
            SELECT DISTINCT lower(trim(agency)) AS agency_key FROM awards
            WHERE lower(trim(supplier)) = lower({name})
              AND lower(trim(agency)) NOT IN ('', 'unknown') AND trim(ref_no) <> ''
        ), candidates AS (
            SELECT lower(trim(supplier)) AS supplier_key, lower(trim(agency)) AS agency_key,
                   trim(supplier) AS supplier, trim(agency) AS agency, ref_no, url, scraped_at,
                   row_number() OVER (
                       PARTITION BY lower(trim(supplier)), lower(trim(agency)) ORDER BY ref_no, supplier
                   ) AS position
            FROM awards
            WHERE lower(trim(agency)) IN (SELECT agency_key FROM served)
              AND lower(trim(supplier)) NOT IN ('', 'unknown') AND trim(ref_no) <> ''
        ), edges AS (
            SELECT *, row_number() OVER (PARTITION BY supplier_key ORDER BY agency_key) AS sample_no
            FROM candidates WHERE position = 1
        ), ranked AS (
            SELECT supplier_key, min(supplier) AS supplier, supplier_key = lower({name}) AS is_subject,
                   count(*) AS agency_count
            FROM edges GROUP BY supplier_key
            HAVING is_subject OR count(*) >= 2
            ORDER BY is_subject DESC, agency_count DESC, supplier_key LIMIT {group_limit}
        )
        SELECT r.is_subject, r.supplier, r.agency_count, s.agency,
               s.ref_no AS subject_ref, s.url AS subject_url, s.scraped_at AS subject_scraped_at,
               e.ref_no, e.url, e.scraped_at
        FROM ranked r JOIN edges e ON e.supplier_key = r.supplier_key
        JOIN edges s ON s.supplier_key = lower({name}) AND s.agency_key = e.agency_key
        WHERE e.sample_no <= CASE WHEN r.is_subject THEN 100 ELSE {sample_size} END
        ORDER BY r.is_subject DESC, r.agency_count DESC, r.supplier_key, e.agency_key"
    )
    .select_as::<Match>()
    .await?;

    let mut result = SupplierNetwork {
        supplier: name.to_owned(),
        agency_count: 0,
        agencies_served: Vec::new(),
        peers: Vec::new(),
        has_more_peers: false,
        caveat: "Shared agencies in cached awards do not establish competing bids, affiliation or collusion. Verify name variants and cache coverage.",
    };
    for row in rows {
        if row.is_subject {
            result.agency_count = row.agency_count;
            result.agencies_served.push(row.agency);
            continue;
        }
        if result.peers.last().is_none_or(|peer| peer.supplier != row.supplier) {
            if result.peers.len() == MAX_PEERS {
                result.has_more_peers = true;
                break;
            }
            result.peers.push(Peer {
                supplier: row.supplier,
                shared_agencies: row.agency_count,
                sample: Vec::new(),
            });
        }
        result.peers.last_mut().unwrap().sample.push(Overlap {
            agency: row.agency,
            subject_award: Reference {
                ref_no: row.subject_ref,
                url: row.subject_url,
                scraped_at: row.subject_scraped_at,
            },
            peer_award: Reference {
                ref_no: row.ref_no,
                url: row.url,
                scraped_at: row.scraped_at,
            },
        });
    }
    Ok(result)
}
