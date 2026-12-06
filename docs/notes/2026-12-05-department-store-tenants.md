# Shops inside department stores

## Background

[#992](https://github.com/brawer/osmdiffs/issues/992) noted that many ATP features in Japan that nothing matches are
tenants of a mall, department store or station building, and proposed making them `located_in` the OSM area around
them. The mall half came with the `mall` rule ([#1067](https://github.com/brawer/osmdiffs/issues/1067),
[mall tenants](2026-11-28-mall-tenants.md)). This note covers department stores (`shop=department_store`), which
the issue counted as the smallest host of 817 unmatched Japanese features. Station areas and supermarkets are left
out: station outlines often cover the square and nearby buildings, and a separate shop inside a large supermarket
outline is hard to tell from a counter of the supermarket.

## The change

A new `located_in` rule, `department_store`. An ATP shop, restaurant, hotel or school that nothing matched, and that
has no other host in OSM, is `located_in` the OSM department store whose area contains its point. The rule shares
its code with `mall` (`Host::Mall` with a `category`) and leaves out the same features: street furniture, postal
partners, ATMs and money transfer agents, and a department store with the feature's own `brand:wikidata` or a `name`
or `brand` that begins with the feature's. A department store is never `located_in` another one.

Two choices differ from `mall`, both from the eval below.

- **Areas only.** The first run also took a department-store node within 30 m, as for malls. Nodes then gave 56 of
  102 rows in Berlin, Switzerland and the UAE, and about half of them were wrong: shops in a mall next to a node for
  TK Maxx, Woolworth or HEMA (which OSM often tags `shop=department_store`), BMW showrooms next to a node `سنتر بوينت`,
  car dealers next to `PanGas & More`. The right ones (`Lacoste Corner Globus Bern`) were in department stores that
  OSM maps only as a node. They stay `missing_in_osm`, as on main.
- **After the mall.** The second run tried the department store first, as the nearer host. That moved 70 rows from
  `mall` to `department_store`. Some were right (`Sunglass Hut at Macy's`, Max Mara in 香林坊大和), but more were
  wrong: ATP puts 18 shops of the South Shore Plaza in Braintree, MA, at a point inside the mall's Target, and three
  Brazilian mall shops at a point inside a 844 m² Pernambucanas. In Japan, ららぽーと福岡 and イオンモール佐野新都市 are
  tagged both `shop=mall` and `shop=department_store`, so their tenants only changed rule. Now the mall goes first,
  and a shop in a department store inside a mall stays `located_in` the mall.

As for a mall, a department store with tenants is never a deletion candidate, but doesn't count as matched for local
coverage.

## Results in the eval regions

Each run used ATP of 2026-11-28, filtered by `addr:country`, and ran the full pipeline with osmdiffs at a7a7711
(main) and with this change. The extracts were the [eval regions](2026-11-06-eval-regions.md), Switzerland and Japan.
Île-de-France is missing, because its extract couldn't be downloaded. Only ATP features inside the region's polygon
count (`cmp992.py`).

| region | `missing_in_osm` rows | `located_in` department store | department stores | creates | new creates | creates that got a host |
|---|---:|---:|---:|---:|---:|---:|
| Japan | 332,929 → 332,173 | 756 | 153 | 60,122 → 60,124 | 2 | 196 |
| Thailand | 12,856 → 12,756 | 100 | 32 | 2,493 → 2,493 | 0 | 3 |
| Germany: Berlin | 5,536 → 5,504 | 32 | 5 | 168 → 168 | 0 | 0 |
| US: Massachusetts | 16,464 → 16,435 | 29 | 25 | 2,031 → 2,031 | 0 | 8 |
| Switzerland | 71,752 → 71,738 | 14 | 6 | 1,393 → 1,393 | 0 | 0 |
| Brazil: Sudeste | 13,283 → 13,277 | 6 | 6 | 2,504 → 2,504 | 0 | 0 |
| India: Tamil Nadu | 5,362 → 5,360 | 2 | 2 | 3,029 → 3,029 | 0 | 0 |
| India: Karnataka | 5,102 → 5,101 | 1 | 1 | 2,815 → 2,815 | 0 | 0 |
| United Arab Emirates | 3,606 → 3,606 | 0 | 0 | 161 → 161 | 0 | 0 |
| Kenya | 879 → 879 | 0 | 0 | 228 → 228 | 0 | 0 |

No match, `mall` row or modify changed in any region. One deletion candidate is gone: a Macy's in Massachusetts
(way/257087755) that the Macy's spider no longer lists, but that holds a BOSS Menswear Shop in ATP.

In Japan, the hosts are mostly the big department stores: 伊勢丹 新宿店本館, 日本橋三越本店, 大丸, 近鉄百貨店, 髙島屋,
そごう. The top spiders are `godiva_chocolatier_jp`, `palcloset`, `takarakuji_jp`, `max_mara_fashion_group` and
`daiso_sangyo_jp`. I read 30 random Japanese rows. 27 are in their department store, often by its name in the ATP
address (`小田急百貨店町田店８階`, `ながの東急百貨店5F`). Three are doubtful: a くら寿司 at `コミュニティプラザ・コルソ7F` inside
an unnamed department store outline in Urawa, a くら寿司 at ラクア緑井 inside 天満屋, whose outline seems to cover the
whole complex, and a Weekend Max Mara whose address is at Daimaru Kobe but whose point is in 神戸阪急.

Elsewhere:

- Berlin: all 32 are in KaDeWe (Gucci, Prada, Hermès, …) or a Galeria (essanelle, Bonita, Cigo).
- Switzerland: all 14 are in a Globus or Manor (Lacoste, Prada, k kiosk).
- Thailand: KFC, Dairy Queen, Café Amazon and Swensen's in Robinson, Big C, Fashion Island and Chaiseang. Some of
  these OSM features are malls tagged as department stores, which is still the right building.
- Massachusetts: Pizza Hut Express in Target and Subway in Walmart, which OSM tags `shop=department_store`, and
  `Sunglass Hut at Macy's`. Doubtful are a Nordstrom Rack inside a Ross, a CrossFit and a Dollar Tree inside a Savers,
  and a Hot Topic inside `Shopper's Find`: likely ATP points in the wrong unit of a strip mall.
- Brazil: Cacau Show kiosks in Havan stores, but also a Pague Menos inside a 291 m² Lojas Americanas, which is likely a
  position error.

Most rows don't change the edits, since their create was held back anyway. Where a create was already made, it now
has the department store as its `host` (207 in all). The 2 new creates are au shops in ららぽーと柏の葉 and フジグラン緑井,
which OSM tags as department stores: as for malls, the host is left out of `similar_osm`, so its name no longer holds
them back.

## Speed

The conflate step took 32.1 s → 30.2 s in Switzerland, 132.7 s → 137.0 s in Japan and 235.1 s → 235.7 s in
Massachusetts, each from a single run. Each ATP feature that would be missing and is in no mall makes one more index
query.
