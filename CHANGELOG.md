# Changelog

## [0.10.4](https://github.com/brawer/osmdiffs/compare/v0.10.3...v0.10.4) (2027-01-02)


### 🆕 Enhancements

* **address:** find Turkish streets that OSM spells otherwise ([#1472](https://github.com/brawer/osmdiffs/issues/1472)) ([f503856](https://github.com/brawer/osmdiffs/commit/f503856feef46987c91fd0f0e6ce79acad77dfad))
* **address:** parse Italian addresses ([#1473](https://github.com/brawer/osmdiffs/issues/1473)) ([ca5f1c8](https://github.com/brawer/osmdiffs/commit/ca5f1c8ac81a843d7f5ab6ad2a823f3aec128caf))


### 🐞 Bug Fixes

* **conflate:** keep the warning marker out of address.tags ([#1469](https://github.com/brawer/osmdiffs/issues/1469)) ([20cde4b](https://github.com/brawer/osmdiffs/commit/20cde4b73259dbe239507b2bea34a1270692d6d6))


### 📚 Documentation

* measurements from the v0.10.3 planet run ([#1470](https://github.com/brawer/osmdiffs/issues/1470)) ([344f8eb](https://github.com/brawer/osmdiffs/commit/344f8eb2a96c12153202780df14ad6b41b48ea82))

## [0.10.3](https://github.com/brawer/osmdiffs/compare/v0.10.2...v0.10.3) (2027-01-02)


### 🆕 Enhancements

* **address:** find localities and villages in Indian one-line addresses ([#1433](https://github.com/brawer/osmdiffs/issues/1433)) ([1b58e36](https://github.com/brawer/osmdiffs/commit/1b58e36b62a89e8f9b8d6763a31a552e826100b6))
* **address:** find more Hungarian streets ([#1420](https://github.com/brawer/osmdiffs/issues/1420)) ([23c0640](https://github.com/brawer/osmdiffs/commit/23c064010fb62e1e00d11575f7944a88645950c5))
* **address:** find streets in Indian one-line addresses ([#1421](https://github.com/brawer/osmdiffs/issues/1421)) ([1b2e902](https://github.com/brawer/osmdiffs/commit/1b2e9028cf782b54b641144ab8dc7deb124076be))
* **address:** Georgian villages and microdistricts as addr:place ([#1465](https://github.com/brawer/osmdiffs/issues/1465)) ([57c2bbd](https://github.com/brawer/osmdiffs/commit/57c2bbddbae23b51c2d0faff4e5cde7e05ed8477)), refs [#1452](https://github.com/brawer/osmdiffs/issues/1452)
* **address:** Hungarian roads and kilometres ([#1464](https://github.com/brawer/osmdiffs/issues/1464)) ([6d29662](https://github.com/brawer/osmdiffs/commit/6d29662097f63e760043bbcf0bd6222d41745138))
* **address:** Hungarian streets without a house number ([#1463](https://github.com/brawer/osmdiffs/issues/1463)) ([b80d5b5](https://github.com/brawer/osmdiffs/commit/b80d5b5c2febe16dd1368959a1e429ef96b036a5))
* **address:** Nigerian and Ghanaian streets among landmarks ([#1467](https://github.com/brawer/osmdiffs/issues/1467)) ([9c500f9](https://github.com/brawer/osmdiffs/commit/9c500f9da8093141b05f04c994e28c98876e0451))
* **address:** parse Australian address lines ([#1432](https://github.com/brawer/osmdiffs/issues/1432)) ([d9104ed](https://github.com/brawer/osmdiffs/commit/d9104ed4360f2d7cbf61c1d2f78f8ac923fc9868))
* **address:** parse Danish spellings, floors and postal districts ([#1450](https://github.com/brawer/osmdiffs/issues/1450)) ([2722938](https://github.com/brawer/osmdiffs/commit/27229386904ba91e4dd8e5c3bcac7ac1e6ab075d))
* **address:** parse Georgian one-line addresses ([#1446](https://github.com/brawer/osmdiffs/issues/1446)) ([e7de096](https://github.com/brawer/osmdiffs/commit/e7de09613ef5468ccbff9e93e5fbe879d80d7306))
* **address:** parse Greek kilometres, towns after the number, and Cyprus ([#1407](https://github.com/brawer/osmdiffs/issues/1407)) ([35feeb0](https://github.com/brawer/osmdiffs/commit/35feeb0834b9eb5610554f3a46f98b65b699a5c6)), refs [#1311](https://github.com/brawer/osmdiffs/issues/1311)
* **address:** parse Icelandic streets in the dative case ([#1418](https://github.com/brawer/osmdiffs/issues/1418)) ([27f7e0c](https://github.com/brawer/osmdiffs/commit/27f7e0c3dac3adf9ffbd764cb5aebd8aa061677e))
* **address:** parse Iranian address lines ([#1444](https://github.com/brawer/osmdiffs/issues/1444)) ([7756972](https://github.com/brawer/osmdiffs/commit/775697201097a49498122566e63f9c65202e460d))
* **address:** parse Irish address lines ([#1453](https://github.com/brawer/osmdiffs/issues/1453)) ([3602a03](https://github.com/brawer/osmdiffs/commit/3602a0301e33806ca40ecf5fcc0d9e6cfa57086c))
* **address:** parse Korean road-name addresses ([#1405](https://github.com/brawer/osmdiffs/issues/1405)) ([cd67352](https://github.com/brawer/osmdiffs/commit/cd673527d5d9aa542e6c866b135bb33d00c0a0d8))
* **address:** parse Latvian streets, municipalities and parishes ([#1447](https://github.com/brawer/osmdiffs/issues/1447)) ([8b4f2e9](https://github.com/brawer/osmdiffs/commit/8b4f2e9b0732a25613fb3e4a421c293991055c2a))
* **address:** parse Malaysian, Singaporean and Indonesian address lines ([#1430](https://github.com/brawer/osmdiffs/issues/1430)) ([0720dbc](https://github.com/brawer/osmdiffs/commit/0720dbc8c7e4db3f893b41a3cd31d7aa8e448adb))
* **address:** parse more Dutch, Belgian and Luxembourg address lines ([#1425](https://github.com/brawer/osmdiffs/issues/1425)) ([e6793c0](https://github.com/brawer/osmdiffs/commit/e6793c091f2fd16b8763aedc2d2ef6a6cb4fb1e2))
* **address:** parse more of the Brazilian and Portuguese address lines ([#1417](https://github.com/brawer/osmdiffs/issues/1417)) ([d0d994e](https://github.com/brawer/osmdiffs/commit/d0d994ec35b864e1f9311036c32ec27d07bc4a8a))
* **address:** parse more of the Polish address lines ([#1424](https://github.com/brawer/osmdiffs/issues/1424)) ([0359418](https://github.com/brawer/osmdiffs/commit/0359418fd6d544cbf02c932ec07c1d1f0f7adc9f))
* **address:** parse more of the Swedish and Norwegian address lines ([#1422](https://github.com/brawer/osmdiffs/issues/1422)) ([9c829f2](https://github.com/brawer/osmdiffs/commit/9c829f2bc791333a11227fb4911fdcc46f941540))
* **address:** parse Romanian address lines ([#1423](https://github.com/brawer/osmdiffs/issues/1423)) ([19d98be](https://github.com/brawer/osmdiffs/commit/19d98bec59a8909dfdb285242890f266a74aa138))
* **address:** read mainland Chinese addresses ([#1466](https://github.com/brawer/osmdiffs/issues/1466)) ([40318dc](https://github.com/brawer/osmdiffs/commit/40318dcf21db0f3c344ed0825bce7b5c20f3a8ce))
* **address:** split Colombian addresses such as `Calle 5 # 10-20` ([#1445](https://github.com/brawer/osmdiffs/issues/1445)) ([526f98c](https://github.com/brawer/osmdiffs/commit/526f98c35a2a5e685233722f38d511bf6cad65ba))
* **address:** suggest contact:pobox from post office boxes ([#1403](https://github.com/brawer/osmdiffs/issues/1403)) ([b2bcefa](https://github.com/brawer/osmdiffs/commit/b2bcefacf453d93241a2899d912ff1806869243b))
* **address:** use host names before the street, and old province codes ([#1406](https://github.com/brawer/osmdiffs/issues/1406)) ([ee30fd1](https://github.com/brawer/osmdiffs/commit/ee30fd154731b8a721f71daaf379e30e4ef8dd48))
* **atp:** count features by country, class and Wikidata ID ([#1439](https://github.com/brawer/osmdiffs/issues/1439)) ([39f257b](https://github.com/brawer/osmdiffs/commit/39f257b76df4e9affcac70e958acf4ae87c2ad6d))
* **conflate:** parse Israeli addresses ([#1448](https://github.com/brawer/osmdiffs/issues/1448)) ([060df6c](https://github.com/brawer/osmdiffs/commit/060df6cba0e1181b3b14bbf1fd91eeeaa2ba407b))
* **edits:** suggest addresses in Switzerland, Germany, France and the UK ([#1419](https://github.com/brawer/osmdiffs/issues/1419)) ([fa39c83](https://github.com/brawer/osmdiffs/commit/fa39c834f397b7ee8a298c43bb38d72b2d60605e))
* **metrics:** add located_in to the sparklines of metrics-history.zip ([#1457](https://github.com/brawer/osmdiffs/issues/1457)) ([2c35a24](https://github.com/brawer/osmdiffs/commit/2c35a244f672c3b70322a5041c76cb3c740c637a))
* **metrics:** add regions of the world to metrics-history.zip ([#1449](https://github.com/brawer/osmdiffs/issues/1449)) ([3b8802b](https://github.com/brawer/osmdiffs/commit/3b8802b77ce45f9273e5a3469cccddfaedfe6c82))
* **metrics:** publish metrics-history.zip for the dashboard ([#1441](https://github.com/brawer/osmdiffs/issues/1441)) ([a48268f](https://github.com/brawer/osmdiffs/commit/a48268f3b1bc8440fbe6f629f9cec298326f1b62))
* **metrics:** write a weekly metrics cube to the internal bucket ([#1440](https://github.com/brawer/osmdiffs/issues/1440)) ([6b447f3](https://github.com/brawer/osmdiffs/commit/6b447f3ffffa6443e3d47311a936ab7a118b7176))
* suggest a post office box's own postcode and CEDEX city ([#1415](https://github.com/brawer/osmdiffs/issues/1415)) ([0a69bfd](https://github.com/brawer/osmdiffs/commit/0a69bfda04939ef31ddb070eb0de726d461c7bab))
* suggest French CS and zoned BP boxes, tell US PMB apart ([#1413](https://github.com/brawer/osmdiffs/issues/1413)) ([6cbd59e](https://github.com/brawer/osmdiffs/commit/6cbd59e0ebb34d17bb1ec390609194225ac7b8c7))
* suggest shared phones, faxes and websites with a warning ([#1412](https://github.com/brawer/osmdiffs/issues/1412)) ([a80218d](https://github.com/brawer/osmdiffs/commit/a80218d692ca213d290f322a39ba55b9a1d15a6f)), refs [#1411](https://github.com/brawer/osmdiffs/issues/1411)


### 🐞 Bug Fixes

* **address:** small Hungarian, Latvian, Israeli, Danish and Benelux fixes ([#1462](https://github.com/brawer/osmdiffs/issues/1462)) ([21b29ab](https://github.com/brawer/osmdiffs/commit/21b29ab744be6dc2b293a46225d6adfac8826d0c))
* **conflate:** write New Brunswick's addr:province by its name:en ([#1402](https://github.com/brawer/osmdiffs/issues/1402)) ([b40fa69](https://github.com/brawer/osmdiffs/commit/b40fa691baccb3c47ce8cb492d83556d08bb4b46))
* don't read "и" in "бл.38 и 39" as a block letter ([#1401](https://github.com/brawer/osmdiffs/issues/1401)) ([5e1a636](https://github.com/brawer/osmdiffs/commit/5e1a6364ad83c0b8b085db21ea25df31f9f1186f))
* give "19 et 21" as 19;21, not a range ([#1399](https://github.com/brawer/osmdiffs/issues/1399)) ([d79dba3](https://github.com/brawer/osmdiffs/commit/d79dba352428aedb9e828b31dab232c101086d1c))
* give "19 et 21" as 19;21, not a range ([#1410](https://github.com/brawer/osmdiffs/issues/1410)) ([d79dba3](https://github.com/brawer/osmdiffs/commit/d79dba352428aedb9e828b31dab232c101086d1c))


### 📚 Documentation

* measurements from the v0.10.2 planet run ([#1416](https://github.com/brawer/osmdiffs/issues/1416)) ([4e5e1c6](https://github.com/brawer/osmdiffs/commit/4e5e1c6eb765d6567b9ab787bfa11edf53d364ae))


### 🚧 Maintenance

* **address:** share text helpers and group the module root ([#1460](https://github.com/brawer/osmdiffs/issues/1460)) ([d96884d](https://github.com/brawer/osmdiffs/commit/d96884d61873f5748be6eb3fe53bc764dd00b295))
* **conflate:** split address lookups by country ([#1461](https://github.com/brawer/osmdiffs/issues/1461)) ([fea8c15](https://github.com/brawer/osmdiffs/commit/fea8c15f130db9390c6ced201afd046f72f8a0aa))
* **deps:** Bump the cargo group with 81 updates ([#1443](https://github.com/brawer/osmdiffs/issues/1443)) ([14ec1d1](https://github.com/brawer/osmdiffs/commit/14ec1d1213a43942dff9c602adfc174cbc14ca04))
* **deps:** Bump the uv group in /scripts with 2 updates ([#1442](https://github.com/brawer/osmdiffs/issues/1442)) ([7d2c22f](https://github.com/brawer/osmdiffs/commit/7d2c22f87962bd13945cb8408937e33f68bf5ecf))

## [0.10.2](https://github.com/brawer/osmdiffs/compare/v0.10.1...v0.10.2) (2026-12-30)


### 🆕 Enhancements

* **address:** add addr:city and addr:district to Taiwanese addresses ([#1379](https://github.com/brawer/osmdiffs/issues/1379)) ([a2ecd75](https://github.com/brawer/osmdiffs/commit/a2ecd758d79a58ca87e780ae81fc465302f36b52))
* **address:** add addr:hamlet and addr:neighbourhood to Taiwanese addresses ([#1387](https://github.com/brawer/osmdiffs/issues/1387)) ([defc5e1](https://github.com/brawer/osmdiffs/commit/defc5e182f520de9950f014d8d533c71d47fbed3))
* **address:** give the state's names, and recognize Japanese prefectures ([#1374](https://github.com/brawer/osmdiffs/issues/1374)) ([4d4605f](https://github.com/brawer/osmdiffs/commit/4d4605f5b32431fdd5fb98f1f0879733cc68ac87))
* **address:** parse Finnish and Estonian addresses ([#1385](https://github.com/brawer/osmdiffs/issues/1385)) ([86452f5](https://github.com/brawer/osmdiffs/commit/86452f56f22787b8d4360c1bf28ae4747c9ba5a6))
* **address:** parse more Brazilian and Portuguese address lines ([#1397](https://github.com/brawer/osmdiffs/issues/1397)) ([ca5c75f](https://github.com/brawer/osmdiffs/commit/ca5c75fdea963e229473061ba66a451e5f9cf70f))
* **address:** parse more Brazilian and Portuguese addresses ([#1393](https://github.com/brawer/osmdiffs/issues/1393)) ([b294d77](https://github.com/brawer/osmdiffs/commit/b294d77451155a11251bee1aab2e10b6c9f86733))
* **address:** pass on every claim that OSM records in disputed areas ([#1392](https://github.com/brawer/osmdiffs/issues/1392)) ([086cc5e](https://github.com/brawer/osmdiffs/commit/086cc5e956dbae760c164b488ab29ef6346c56db))
* **address:** put Austria's Top numbers into addr:door ([#1386](https://github.com/brawer/osmdiffs/issues/1386)) ([cb50cba](https://github.com/brawer/osmdiffs/commit/cb50cbafe9bf4feb74b89423cb57acfd89242fb7))
* **address:** split more Taiwanese address lines ([#1388](https://github.com/brawer/osmdiffs/issues/1388)) ([5b9153a](https://github.com/brawer/osmdiffs/commit/5b9153ab4ee143a583d3b1eba94d6a351f0d1828))
* **address:** split Taiwanese addresses written in Chinese order ([#1378](https://github.com/brawer/osmdiffs/issues/1378)) ([aad9d85](https://github.com/brawer/osmdiffs/commit/aad9d852112d2ee871729900b6929cdfc948ee4e))
* **address:** split Taiwanese village addresses without a street ([#1384](https://github.com/brawer/osmdiffs/issues/1384)) ([7835fb7](https://github.com/brawer/osmdiffs/commit/7835fb7f330f453b5ad61efcd635c6c3a1a2bf53))
* **address:** text after the number, compound names, and two streets in addr:street ([#1377](https://github.com/brawer/osmdiffs/issues/1377)) ([115500b](https://github.com/brawer/osmdiffs/commit/115500b686bf84ebcc4954ee1be0e5e18ceae9a8))
* **address:** use local official languages for the address context ([#1390](https://github.com/brawer/osmdiffs/issues/1390)) ([5ad6566](https://github.com/brawer/osmdiffs/commit/5ad6566c78c1a01adb02798afeebef8e2b38f6f3))
* **conflate:** count a corner shop's other street as agreeing ([#1389](https://github.com/brawer/osmdiffs/issues/1389)) ([67d2e38](https://github.com/brawer/osmdiffs/commit/67d2e38e805ce79e7569302eeb13c73de3a219c4))
* **conflate:** keep the unit word in addr:unit outside the US and Canada ([#1376](https://github.com/brawer/osmdiffs/issues/1376)) ([3b57906](https://github.com/brawer/osmdiffs/commit/3b57906e36797bd81560d49f7860a482eb75fb20))
* leave places without an edit out of edits.pmtiles ([#1341](https://github.com/brawer/osmdiffs/issues/1341)) ([5209cde](https://github.com/brawer/osmdiffs/commit/5209cde22f770e8524a0e97813edbc7e6c6421f9))


### 🐞 Bug Fixes

* match brands whose brand:wikidata NSI no longer has ([#1391](https://github.com/brawer/osmdiffs/issues/1391)) ([610befc](https://github.com/brawer/osmdiffs/commit/610befcecc97408b54e0829db11540b40ec29d11))
* match brands whose brand:wikidata NSI no longer has ([#1396](https://github.com/brawer/osmdiffs/issues/1396)) ([610befc](https://github.com/brawer/osmdiffs/commit/610befcecc97408b54e0829db11540b40ec29d11))


### ⚡ Performance

* use mimalloc instead of musl's malloc ([#1373](https://github.com/brawer/osmdiffs/issues/1373)) ([f12e826](https://github.com/brawer/osmdiffs/commit/f12e826439a77653989c7c098a8e45f4336ae41e))


### 📚 Documentation

* measurements from the v0.10.1 planet run ([#1370](https://github.com/brawer/osmdiffs/issues/1370)) ([62f53ee](https://github.com/brawer/osmdiffs/commit/62f53ee1400c3587e0bd422b8fecb7fb5a4f1c47)), refs [#1324](https://github.com/brawer/osmdiffs/issues/1324)
* say where to fetch the logs and outputs of production runs ([#1372](https://github.com/brawer/osmdiffs/issues/1372)) ([784567f](https://github.com/brawer/osmdiffs/commit/784567f95caea005c6534720cd54d4a7be9edc0f))


### 🚧 Maintenance

* **ci:** Bump taiki-e/install-action from 2.91.5 to 2.91.10 ([#1398](https://github.com/brawer/osmdiffs/issues/1398)) ([ecbfe90](https://github.com/brawer/osmdiffs/commit/ecbfe905d25b73a71499644075823ed89c04823c))

## [0.10.1](https://github.com/brawer/osmdiffs/compare/v0.10.0...v0.10.1) (2026-12-27)


### 🆕 Enhancements

* **address:** add the city to the address context ([#1352](https://github.com/brawer/osmdiffs/issues/1352)) ([2581cf7](https://github.com/brawer/osmdiffs/commit/2581cf7340ef12b8a8b922a97d73f19b048f866e))
* **address:** add the neighbourhood to the address context ([#1353](https://github.com/brawer/osmdiffs/issues/1353)) ([09d240e](https://github.com/brawer/osmdiffs/commit/09d240ecad46c5be15679d7319855b46ac64a8ec))
* **address:** add the postcode to the address context ([#1354](https://github.com/brawer/osmdiffs/issues/1354)) ([89f30c8](https://github.com/brawer/osmdiffs/commit/89f30c8fc20cca813aa12e7987809d93bfc5714c))
* **address:** count post office boxes in one-line addresses ([#1366](https://github.com/brawer/osmdiffs/issues/1366)) ([21ab196](https://github.com/brawer/osmdiffs/commit/21ab196f0dc5460300d5a98e28818d8bf41d93e6))
* **address:** fill in the other Czech and Slovak house number from OSM ([#1348](https://github.com/brawer/osmdiffs/issues/1348)) ([ca0a946](https://github.com/brawer/osmdiffs/commit/ca0a94637e3a493715857ae59424101b96bd719c))
* **address:** French streets without numbers, two numbers, and spelling ties ([#1363](https://github.com/brawer/osmdiffs/issues/1363)) ([c15495c](https://github.com/brawer/osmdiffs/commit/c15495cab6db83cb11de020f931a43c1611560e8))
* **address:** match Czech street names that OSM cuts short ([#1349](https://github.com/brawer/osmdiffs/issues/1349)) ([fb0dbf0](https://github.com/brawer/osmdiffs/commit/fb0dbf0c7a21f2c77daa9a80ca5b1da4321af84b))
* **address:** match streets written with initials, everywhere ([#1350](https://github.com/brawer/osmdiffs/issues/1350)) ([275010a](https://github.com/brawer/osmdiffs/commit/275010a7820038deb9d9181c54aae4fb23032b8b))
* **address:** read the houses of associatedStreet relations ([#1360](https://github.com/brawer/osmdiffs/issues/1360)) ([c3504ea](https://github.com/brawer/osmdiffs/commit/c3504ea0ecae5dae83630589d8d0bb2df14d54ae))
* **address:** say how OSM tags the state of a place ([#1351](https://github.com/brawer/osmdiffs/issues/1351)) ([ef1f2ea](https://github.com/brawer/osmdiffs/commit/ef1f2ea7cea5e970a32fc364f450fa299edea6ee))
* **address:** split Japanese addresses in the explicit 番号 form ([#1356](https://github.com/brawer/osmdiffs/issues/1356)) ([dc802d9](https://github.com/brawer/osmdiffs/commit/dc802d9d00d774e24ba051985ebe40235906b8c6))
* **address:** split Japanese short forms on blocks that OSM knows ([#1358](https://github.com/brawer/osmdiffs/issues/1358)) ([38630c6](https://github.com/brawer/osmdiffs/commit/38630c638fc9612e45f1fdb27243579188117de2))
* **address:** split three-street corners, road numbers and milestone cross streets ([#1364](https://github.com/brawer/osmdiffs/issues/1364)) ([27d30e3](https://github.com/brawer/osmdiffs/commit/27d30e3cf44f2e40ecb1d8436b991ac8537e626f))
* **address:** take addr:full when addr:street has no number ([#1361](https://github.com/brawer/osmdiffs/issues/1361)) ([39e41d0](https://github.com/brawer/osmdiffs/commit/39e41d087a5d3a8cd4dff9c09d3866600c8cebcd))
* **conflate:** warn about positions that are likely off ([#1345](https://github.com/brawer/osmdiffs/issues/1345)) ([7e42d27](https://github.com/brawer/osmdiffs/commit/7e42d27c52c987f8b5ff12e1db56c6a6f5b158d5))
* **matching:** fold Japanese spellings in match keys ([#1359](https://github.com/brawer/osmdiffs/issues/1359)) ([ce3d487](https://github.com/brawer/osmdiffs/commit/ce3d48794a94d3207fe9a259a501fee505f55ad2))
* put display names of spiders into details.zip ([#1338](https://github.com/brawer/osmdiffs/issues/1338)) ([3363e8a](https://github.com/brawer/osmdiffs/commit/3363e8a6c89ae80c3a5e811254bb5cadfc252d41))
* say in details.zip why a place led to no edit ([#1340](https://github.com/brawer/osmdiffs/issues/1340)) ([e499ca0](https://github.com/brawer/osmdiffs/commit/e499ca014da8e5533813826ef7a1d9948ea8ce47))
* slim the map tiles and stop publishing conflated.pmtiles ([#1339](https://github.com/brawer/osmdiffs/issues/1339)) ([71cea85](https://github.com/brawer/osmdiffs/commit/71cea8584d05dba202a5a88804e96bb6909cdba1))


### 🐞 Bug Fixes

* **address:** count `Praha 12` as understood when addr:state is Praha ([#1347](https://github.com/brawer/osmdiffs/issues/1347)) ([3dcf75f](https://github.com/brawer/osmdiffs/commit/3dcf75fb542e51debbaaad83ad58064219819c95))
* give ref-less creates of one spider at one point distinct ids ([#1337](https://github.com/brawer/osmdiffs/issues/1337)) ([8352e74](https://github.com/brawer/osmdiffs/commit/8352e747b7fbac93e5251c473c9d38cae5c07046)), refs [#1333](https://github.com/brawer/osmdiffs/issues/1333)


### ⚡ Performance

* **edits:** check phone numbers per thread, in spatial order ([#1342](https://github.com/brawer/osmdiffs/issues/1342)) ([04cdd73](https://github.com/brawer/osmdiffs/commit/04cdd73291e6b4c92c025ba5b740120043b3a8cf))


### 📚 Documentation

* measurements from the v0.10.0 planet run ([#1331](https://github.com/brawer/osmdiffs/issues/1331)) ([106d146](https://github.com/brawer/osmdiffs/commit/106d146c8baea568e4b7ca8732a9dd9d689162b6))
* **notes:** plan for Japanese addresses ([#1357](https://github.com/brawer/osmdiffs/issues/1357)) ([6856c1a](https://github.com/brawer/osmdiffs/commit/6856c1a7865093748bd09d59b03d870b682ec392))
* **outputs:** give an example wording for each warning code ([#1344](https://github.com/brawer/osmdiffs/issues/1344)) ([f89e595](https://github.com/brawer/osmdiffs/commit/f89e5958569959e1d08f99aa7c0ed81f6a630a6b))

## [0.10.0](https://github.com/brawer/osmdiffs/compare/v0.9.10...v0.10.0) (2026-12-23)


### ⚠ BREAKING CHANGES

* `address.line` and `address.unparsed` of conflated.parquet are now `atp.address_line.text` and `atp.address_line.unparsed`.
* **edits:** give warnings a code and params in edits.parquet and the tiles ([#1302](https://github.com/brawer/osmdiffs/issues/1302))

### 🆕 Enhancements

* **address:** Czech and Slovak village addresses and house numbers ([#1305](https://github.com/brawer/osmdiffs/issues/1305)) ([1680b2b](https://github.com/brawer/osmdiffs/commit/1680b2bb3e95e84c1daefe43e5fafcb2a724cad7))
* **address:** find more French addresses ([#1309](https://github.com/brawer/osmdiffs/issues/1309)) ([9f599df](https://github.com/brawer/osmdiffs/commit/9f599dfbf589b1aba5292b7a113da6a157db4ed3))
* **address:** find streets by the addr:street of OSM's own addresses ([#1275](https://github.com/brawer/osmdiffs/issues/1275)) ([4be7291](https://github.com/brawer/osmdiffs/commit/4be72914c1138b389a48a96af21c0568c6f96ff8))
* **address:** find village addresses and OSM's spelling variants in DACH ([#1304](https://github.com/brawer/osmdiffs/issues/1304)) ([7ce2b0c](https://github.com/brawer/osmdiffs/commit/7ce2b0c780c47df7c0e9d687182ce183b224d1ab))
* **address:** handle remaining S/N lines and Poste Italiane box numbers ([#1289](https://github.com/brawer/osmdiffs/issues/1289)) ([096ce99](https://github.com/brawer/osmdiffs/commit/096ce99a5a089d069ab0954cbf0e92b3fa339abd))
* **address:** match Québec street names in either word order ([#1279](https://github.com/brawer/osmdiffs/issues/1279)) ([630a5e3](https://github.com/brawer/osmdiffs/commit/630a5e377e5c316eec84bd06092249224091fb0d))
* **address:** match streets with a direction after the type, warn reviewers about the side ([#1277](https://github.com/brawer/osmdiffs/issues/1277)) ([8bb7ac9](https://github.com/brawer/osmdiffs/commit/8bb7ac93f005fa45f47fd87d9c18127e9cbd4ee0))
* **address:** match US and Canadian highway names written differently ([#1276](https://github.com/brawer/osmdiffs/issues/1276)) ([f3b94de](https://github.com/brawer/osmdiffs/commit/f3b94de8eb6b06dbfc9308f5fd67f2493840fba8))
* **address:** match US and Canadian streets with a missing type or direction ([#1280](https://github.com/brawer/osmdiffs/issues/1280)) ([c4ac197](https://github.com/brawer/osmdiffs/commit/c4ac197f5505eafb47b9d96b5ca74fe002747201))
* **address:** parse and find Greek addresses ([#1308](https://github.com/brawer/osmdiffs/issues/1308)) ([abe0d69](https://github.com/brawer/osmdiffs/commit/abe0d69ea48d2012a228d2843fc0d2bd5f04ef44))
* **address:** split Bulgarian blocks on a street, and find streets without ул. ([#1303](https://github.com/brawer/osmdiffs/issues/1303)) ([aa6d28b](https://github.com/brawer/osmdiffs/commit/aa6d28bd0a984f9e090e7a05d68953760a95df74))
* **address:** split grid and numbered-street addresses of the US and Canada ([#1267](https://github.com/brawer/osmdiffs/issues/1267)) ([a2cdebb](https://github.com/brawer/osmdiffs/commit/a2cdebb4fdbfad07658c9ea2fe0d3b1706aba9cf))
* **address:** split Hungarian addresses with a dot after the house number ([#1299](https://github.com/brawer/osmdiffs/issues/1299)) ([cffa87c](https://github.com/brawer/osmdiffs/commit/cffa87cbc4c9901df06f1eebfbe13e9abd069d3a)), refs [#1293](https://github.com/brawer/osmdiffs/issues/1293)
* **address:** tag Hungarian parcel numbers as addr:conscriptionnumber ([#1300](https://github.com/brawer/osmdiffs/issues/1300)) ([4887320](https://github.com/brawer/osmdiffs/commit/488732064d5e785aca4328c589a5d6c76a1c1320))
* **address:** units without a unit word, buildings and floor names ([#1278](https://github.com/brawer/osmdiffs/issues/1278)) ([5e0cfbc](https://github.com/brawer/osmdiffs/commit/5e0cfbc06aa36d838b63c745b746482829197646))
* **address:** write addr:state as OSM does, by a hand-written table ([#1264](https://github.com/brawer/osmdiffs/issues/1264)) ([d504c54](https://github.com/brawer/osmdiffs/commit/d504c5461facfccbd48e6a6761498ac5787d6735))
* **admin:** keep each unit's ISO 3166-2 code in the admin-unit table ([#1285](https://github.com/brawer/osmdiffs/issues/1285)) ([637e092](https://github.com/brawer/osmdiffs/commit/637e092c01a7b39ed5976de408276d84cbc38b71))
* **admin:** keep each unit's Wikidata item in the admin-unit table ([#1284](https://github.com/brawer/osmdiffs/issues/1284)) ([afbf4e1](https://github.com/brawer/osmdiffs/commit/afbf4e1a83a7027a456e36265dc542c257b961b8))
* **conflate:** add address.context.country.code ([#1282](https://github.com/brawer/osmdiffs/issues/1282)) ([5314b3f](https://github.com/brawer/osmdiffs/commit/5314b3fee8871521cda66bd2472010f00ecdad01))
* **conflate:** add country and state Wikidata ids and state code to address.context ([#1286](https://github.com/brawer/osmdiffs/issues/1286)) ([99d565e](https://github.com/brawer/osmdiffs/commit/99d565ed385f3495657d7ab89ae543ee80b82149))
* **conflate:** add near_border to address.context.country and state ([#1288](https://github.com/brawer/osmdiffs/issues/1288)) ([04ccf50](https://github.com/brawer/osmdiffs/commit/04ccf504937dde7e39ec299b0cccf318e66287f9))
* **conflate:** split US units after the street and keep their word ([#1298](https://github.com/brawer/osmdiffs/issues/1298)) ([070a45d](https://github.com/brawer/osmdiffs/commit/070a45d27b817dd2861c5fb4405a08644cfeccc7))
* **edits:** give warnings a code and params in edits.parquet and the tiles ([df3ca3b](https://github.com/brawer/osmdiffs/commit/df3ca3bdbc7cd46b0ecc1df49511064625b76c97)), refs [#1177](https://github.com/brawer/osmdiffs/issues/1177)
* **edits:** give warnings a code and params in edits.parquet and the tiles ([#1302](https://github.com/brawer/osmdiffs/issues/1302)) ([df3ca3b](https://github.com/brawer/osmdiffs/commit/df3ca3bdbc7cd46b0ecc1df49511064625b76c97))
* **edits:** put the likely shift of Google Maps camera centers on unmatched points ([#1297](https://github.com/brawer/osmdiffs/issues/1297)) ([dd47dca](https://github.com/brawer/osmdiffs/commit/dd47dca43cb21c6a9057b08c3e906249a19c7b4c)), refs [#1296](https://github.com/brawer/osmdiffs/issues/1296)
* **logging:** log CPU time, CPU steal and page faults with each step ([#1263](https://github.com/brawer/osmdiffs/issues/1263)) ([8a59b18](https://github.com/brawer/osmdiffs/commit/8a59b187688dbcca93477b83cf8dc01e995e7581))
* move the one-line address of conflated.parquet into atp.address_line ([#1327](https://github.com/brawer/osmdiffs/issues/1327)) ([5572b89](https://github.com/brawer/osmdiffs/commit/5572b8991e865cccf0ca165f3f0646fbbd7f7d04)), refs [#1318](https://github.com/brawer/osmdiffs/issues/1318)
* point map features to their block in details.zip ([#1330](https://github.com/brawer/osmdiffs/issues/1330)) ([5820e09](https://github.com/brawer/osmdiffs/commit/5820e09ac47116e5df37fb07f2e838d81c9cbc01))
* sort conflated.parquet by the OpenStreetMap position first ([#1326](https://github.com/brawer/osmdiffs/issues/1326)) ([3a10d45](https://github.com/brawer/osmdiffs/commit/3a10d455e412533b070da26d70b56a61351e494c))
* warn about corrected and converted ATP positions ([#1328](https://github.com/brawer/osmdiffs/issues/1328)) ([c4247e6](https://github.com/brawer/osmdiffs/commit/c4247e61421d9ddaad09609585538a606f19a84e)), refs [#1320](https://github.com/brawer/osmdiffs/issues/1320)
* write details.zip with everything the map shows after a click ([#1329](https://github.com/brawer/osmdiffs/issues/1329)) ([1a591a9](https://github.com/brawer/osmdiffs/commit/1a591a9e7b712eff6d758b189faff680639cc0e4))


### 🐞 Bug Fixes

* **address:** split Canadian unit-civic numbers, read bare # units in the US and Canada ([#1266](https://github.com/brawer/osmdiffs/issues/1266)) ([7c1702f](https://github.com/brawer/osmdiffs/commit/7c1702f195117893a639618d3598c1ccf3ee6b2d))
* **atp:** ignore address fields that ATP parsed by libpostal ([#1291](https://github.com/brawer/osmdiffs/issues/1291)) ([a827575](https://github.com/brawer/osmdiffs/commit/a827575de121709c254debab7ddc99ae7ee8d560)), refs [#1290](https://github.com/brawer/osmdiffs/issues/1290)


### ⚡ Performance

* **spider-stats:** write one row group, so the footer stays small ([#1295](https://github.com/brawer/osmdiffs/issues/1295)) ([674ee35](https://github.com/brawer/osmdiffs/commit/674ee3596a56559e262b0696cbfc9b7d95e3cdcd))


### 📚 Documentation

* design note on feature details in one request per click ([#1325](https://github.com/brawer/osmdiffs/issues/1325)) ([80065b7](https://github.com/brawer/osmdiffs/commit/80065b7ea643bfad1308fb1050cd6c1781d0b913))
* measurements from the v0.9.10 planet run ([#1261](https://github.com/brawer/osmdiffs/issues/1261)) ([e07a97f](https://github.com/brawer/osmdiffs/commit/e07a97f9d9c7abac060f2db07f0d26ec1f29040d))


### 🚧 Maintenance

* **ci:** Bump actions/create-github-app-token from 3.4.0 to 3.5.0 ([#1314](https://github.com/brawer/osmdiffs/issues/1314)) ([fceb082](https://github.com/brawer/osmdiffs/commit/fceb082c8202c926de45426a267389a46ffe3ad4))
* **ci:** Bump awalsh128/cache-apt-pkgs-action from 2.0.4 to 2.1.0 ([#1316](https://github.com/brawer/osmdiffs/issues/1316)) ([4355a50](https://github.com/brawer/osmdiffs/commit/4355a509bb6d54c50881b706a4577bfbf266f2a7))
* **ci:** Bump googleapis/release-please-action from 5.0.2 to 5.0.4 ([#1315](https://github.com/brawer/osmdiffs/issues/1315)) ([7851362](https://github.com/brawer/osmdiffs/commit/7851362eb20467c96d3fb22c88bfc94241c78226))
* **ci:** Bump taiki-e/install-action from 2.91.1 to 2.91.5 ([#1313](https://github.com/brawer/osmdiffs/issues/1313)) ([b4c0961](https://github.com/brawer/osmdiffs/commit/b4c09619f5c4146544bcf098f21fdf58f915a6fc))
* **ci:** Bump the codeql group with 3 updates ([#1312](https://github.com/brawer/osmdiffs/issues/1312)) ([8f5f6a2](https://github.com/brawer/osmdiffs/commit/8f5f6a2c73ff051a781804cf12e8e0ae6b3f6419))

## [0.9.10](https://github.com/brawer/osmdiffs/compare/v0.9.9...v0.9.10) (2026-12-17)


### 🆕 Enhancements

* **address:** count Turkish neighbourhoods found by boundaries ([#1247](https://github.com/brawer/osmdiffs/issues/1247)) ([630c370](https://github.com/brawer/osmdiffs/commit/630c3705f1e5f6c92a49b45c43c3b383f6cd302b))
* **address:** normalize addr:city to OSM's spelling around the feature ([#1243](https://github.com/brawer/osmdiffs/issues/1243)) ([11eca22](https://github.com/brawer/osmdiffs/commit/11eca224300fb651ed1c4319137d0f95445dc9e3))
* **address:** split and look up addresses in microdistricts ([#1250](https://github.com/brawer/osmdiffs/issues/1250)) ([80baef4](https://github.com/brawer/osmdiffs/commit/80baef4732386e9d5a931a1ebc7551b132b42412))
* **address:** split postcodes and recognise places in one-line addresses ([#1242](https://github.com/brawer/osmdiffs/issues/1242)) ([777675a](https://github.com/brawer/osmdiffs/commit/777675a10f0812220741a0f8e8826e292d26c614))
* **address:** suggest addr:place for Russian villages without streets ([#1251](https://github.com/brawer/osmdiffs/issues/1251)) ([a5155b1](https://github.com/brawer/osmdiffs/commit/a5155b10ea386e15032dde325ffd7f52bb4df6ff))
* **address:** tag the canton of a Swiss city as addr:state ([#1245](https://github.com/brawer/osmdiffs/issues/1245)) ([39a3c93](https://github.com/brawer/osmdiffs/commit/39a3c9338d8e4754b2ae846707b716902ce04537))
* **address:** take addr:city from one-line addresses ([#1246](https://github.com/brawer/osmdiffs/issues/1246)) ([91beea8](https://github.com/brawer/osmdiffs/commit/91beea8071c27962834dc0ef8c3d42df72e52a1b))
* **spider-stats:** count coarse and fine addresses by spider and country ([#1252](https://github.com/brawer/osmdiffs/issues/1252)) ([37f1433](https://github.com/brawer/osmdiffs/commit/37f14332aca56d26c608cfb0a9f07a73d5c1637e))
* tighten car park matching (10 m by brand, 5 m by position, skip private or oversized lots) ([#1258](https://github.com/brawer/osmdiffs/issues/1258)) ([3e86ac6](https://github.com/brawer/osmdiffs/commit/3e86ac656ed2956951855a7ca80339fbdb24869f))


### 🐞 Bug Fixes

* **address:** leave the canton out of Swiss addr:city ([#1244](https://github.com/brawer/osmdiffs/issues/1244)) ([b674f0a](https://github.com/brawer/osmdiffs/commit/b674f0a77e8bed04ecaecfd6be0e46e70e073318))
* **address:** log addr:state rewrites without countries, thin conventions or level changes ([#1260](https://github.com/brawer/osmdiffs/issues/1260)) ([09839aa](https://github.com/brawer/osmdiffs/commit/09839aa3691ea9a3ffbec7c5e0b9a3753f5b8b0a))
* **address:** split the remaining Turkish address lines ([#1241](https://github.com/brawer/osmdiffs/issues/1241)) ([06aea1b](https://github.com/brawer/osmdiffs/commit/06aea1b20fa615852ed7ea49bded9c305e1c4e43)), closes [#1199](https://github.com/brawer/osmdiffs/issues/1199)
* **admin:** keep a polygon unsimplified if simplifying breaks it ([#1239](https://github.com/brawer/osmdiffs/issues/1239)) ([8b3ad7c](https://github.com/brawer/osmdiffs/commit/8b3ad7c039f782b4a86cb1937bafe1e7723cb7d4))
* **admin:** keep every coordinate when assembling units ([#1237](https://github.com/brawer/osmdiffs/issues/1237)) ([043b6bf](https://github.com/brawer/osmdiffs/commit/043b6bf03e47c37501cea1bd82c663f9d1459fa1))
* **geometry:** simplify over-budget features with Douglas–Peucker ([#1240](https://github.com/brawer/osmdiffs/issues/1240)) ([e297587](https://github.com/brawer/osmdiffs/commit/e29758719a05a0a619a668d5c2ffd9bd4e7222e6))


### ⚡ Performance

* **admin:** cover each polygon of a unit on its own ([#1234](https://github.com/brawer/osmdiffs/issues/1234)) ([04d5f7f](https://github.com/brawer/osmdiffs/commit/04d5f7f8fffc3a013b96dd3d85e1566dbcb14e5a))
* **admin:** simplify member ways once before stitching ([#1236](https://github.com/brawer/osmdiffs/issues/1236)) ([f8b1470](https://github.com/brawer/osmdiffs/commit/f8b1470ac508ea3e672efdee3ad10eb59b7f43c4))
* **geometry:** make polygon validity and ring keys O(n log n) ([#1233](https://github.com/brawer/osmdiffs/issues/1233)) ([f0f594f](https://github.com/brawer/osmdiffs/commit/f0f594f87f7c2a325b4a685919a71db288c56017))
* **geometry:** simplify over-budget features with Douglas–Peucker ([e297587](https://github.com/brawer/osmdiffs/commit/e29758719a05a0a619a668d5c2ffd9bd4e7222e6))


### 📚 Documentation

* measurements from the v0.9.9 planet run ([#1228](https://github.com/brawer/osmdiffs/issues/1228)) ([f2d7eac](https://github.com/brawer/osmdiffs/commit/f2d7eac84e750d2339077ef0d5cf00d9145a0f0d))


### 🚧 Maintenance

* **ci:** Bump awalsh128/cache-apt-pkgs-action from 2.0.3 to 2.0.4 ([#1254](https://github.com/brawer/osmdiffs/issues/1254)) ([a30cbc5](https://github.com/brawer/osmdiffs/commit/a30cbc585895b165e58b1823fdbf1884ead675fd))
* **ci:** Bump googleapis/release-please-action from 5.0.0 to 5.0.2 ([#1256](https://github.com/brawer/osmdiffs/issues/1256)) ([2a880c6](https://github.com/brawer/osmdiffs/commit/2a880c6cb0e9c890770c626e46e4b363f07c098e))
* **ci:** Bump taiki-e/install-action from 2.90.15 to 2.91.1 ([#1255](https://github.com/brawer/osmdiffs/issues/1255)) ([74e620d](https://github.com/brawer/osmdiffs/commit/74e620d15273229ef9f7b92ed7ab7520db743a59))
* **ci:** Bump the codeql group with 3 updates ([#1253](https://github.com/brawer/osmdiffs/issues/1253)) ([48c7ce1](https://github.com/brawer/osmdiffs/commit/48c7ce181f6d494d2baab5dfc909e2aeb7349d82))
* **deps:** update geo to 0.34 and use its polygon validation again ([#1235](https://github.com/brawer/osmdiffs/issues/1235)) ([5f72bb1](https://github.com/brawer/osmdiffs/commit/5f72bb174024b495b718695f322a776bae9befc7))
* **tables:** share file-layout helpers between admin and street tables ([#1257](https://github.com/brawer/osmdiffs/issues/1257)) ([af4d2f0](https://github.com/brawer/osmdiffs/commit/af4d2f0a526959e5d0f5f6d6a21bfc3458efb6f9))

## [0.9.9](https://github.com/brawer/osmdiffs/compare/v0.9.8...v0.9.9) (2026-12-14)


### 🆕 Enhancements

* accept backslashes and glued вл in Cyrillic house numbers ([#1227](https://github.com/brawer/osmdiffs/issues/1227)) ([9b767ba](https://github.com/brawer/osmdiffs/commit/9b767babe0b1f9d558f2c67a8fd5bfd142672c99)), closes [#1225](https://github.com/brawer/osmdiffs/issues/1225)
* add addr:neighbourhood to Turkish addresses ([#1187](https://github.com/brawer/osmdiffs/issues/1187)) ([abcb21e](https://github.com/brawer/osmdiffs/commit/abcb21e0f32c40501cd6ad28dcaff0fadb769402))
* build a table of admin units, and log lookups in conflate ([#1211](https://github.com/brawer/osmdiffs/issues/1211)) ([9ef7ab8](https://github.com/brawer/osmdiffs/commit/9ef7ab866eff004e4ac162a2cc3330a625131baa))
* extract floors from address lines into addr:floor ([#1205](https://github.com/brawer/osmdiffs/issues/1205)) ([5c319e6](https://github.com/brawer/osmdiffs/commit/5c319e61906c4d6fb4119fcbc696c8f513bf0c66))
* extract units from address lines into addr:unit ([#1204](https://github.com/brawer/osmdiffs/issues/1204)) ([5c9ebab](https://github.com/brawer/osmdiffs/commit/5c9ebabf8ff60aab672d335ac6c064d78307aec4))
* index streets mapped as relations ([d1e62b4](https://github.com/brawer/osmdiffs/commit/d1e62b4f1738115d36c28171ed4c630c1c7b6358))
* learn addr:state conventions from OSM, and log them ([#1220](https://github.com/brawer/osmdiffs/issues/1220)) ([63da4af](https://github.com/brawer/osmdiffs/commit/63da4af782159a1c0c3093196cfc49f8aa865704))
* match car parks (amenity=parking) by position and brand ([#1218](https://github.com/brawer/osmdiffs/issues/1218)) ([b509eab](https://github.com/brawer/osmdiffs/commit/b509eabd891d32f3697a264c93c5b8d7bc3f48c2))
* read ATP's [@addr](https://github.com/addr):street_address and [@addr](https://github.com/addr):full ([#1209](https://github.com/brawer/osmdiffs/issues/1209)) ([c331613](https://github.com/brawer/osmdiffs/commit/c33161367046b67d37601f193a15c4c69b755116))
* split Cyrillic one-line addresses ([#1189](https://github.com/brawer/osmdiffs/issues/1189)) ([0ff4845](https://github.com/brawer/osmdiffs/commit/0ff4845ab299f52844f6714d430254dde1f510a0))
* split Cyrillic road-and-kilometre addresses, with the kilometre in addr:street ([#1226](https://github.com/brawer/osmdiffs/issues/1226)) ([1041e64](https://github.com/brawer/osmdiffs/commit/1041e64ae866639fcd22c3b2909e344fbd6df20d))
* split more Cyrillic addresses and write their house numbers as OSM does ([#1217](https://github.com/brawer/osmdiffs/issues/1217)) ([6c32378](https://github.com/brawer/osmdiffs/commit/6c3237823bc1116ca8c0eb1793df6ed15c6ed53a))
* split road and kilometre addresses into addr:milestone ([#1190](https://github.com/brawer/osmdiffs/issues/1190)) ([41c7f1c](https://github.com/brawer/osmdiffs/commit/41c7f1c11c779fbbe180b52500363d0f589ec0ae))
* split street corners into addr:street:corner ([#1192](https://github.com/brawer/osmdiffs/issues/1192)) ([570aba6](https://github.com/brawer/osmdiffs/commit/570aba63de9ab3811259e3520ff6bdbfd68653e2))
* split Turkish addresses ([#1186](https://github.com/brawer/osmdiffs/issues/1186)) ([3a0f41a](https://github.com/brawer/osmdiffs/commit/3a0f41aac4de56ab9d651b5d2ede69beeae19e89))
* strip unit words from AllThePlaces' own addr:unit ([#1210](https://github.com/brawer/osmdiffs/issues/1210)) ([da69619](https://github.com/brawer/osmdiffs/commit/da69619b216366443f9fa65f2d777bf57701c36a))
* suggest addr:place and the block for Bulgarian housing-estate addresses ([#1219](https://github.com/brawer/osmdiffs/issues/1219)) ([54ba891](https://github.com/brawer/osmdiffs/commit/54ba89161dbc99648a5252edf8375b8eed534090))
* tag addresses with S/N as nohousenumber=yes ([#1193](https://github.com/brawer/osmdiffs/issues/1193)) ([e48194a](https://github.com/brawer/osmdiffs/commit/e48194afc3b1e13143a73834b747ac626716cb4d))
* write unparsed parts of address lines to conflated.parquet ([#1194](https://github.com/brawer/osmdiffs/issues/1194)) ([56c425f](https://github.com/brawer/osmdiffs/commit/56c425f594fa3903db053f15daacf81bb8a1dd48))


### 🐞 Bug Fixes

* build relation geometry from border members only ([#1216](https://github.com/brawer/osmdiffs/issues/1216)) ([2ff7917](https://github.com/brawer/osmdiffs/commit/2ff79177ca035ba3d236acbdf4d4b1f4b2a0087f))
* **deps:** update serde to 1.0.230 because 1.0.229 was yanked ([#1179](https://github.com/brawer/osmdiffs/issues/1179)) ([d9ec4a9](https://github.com/brawer/osmdiffs/commit/d9ec4a95972ab38cbcd08d492207428018b1bb52))
* index streets mapped as relations ([#1215](https://github.com/brawer/osmdiffs/issues/1215)) ([d1e62b4](https://github.com/brawer/osmdiffs/commit/d1e62b4f1738115d36c28171ed4c630c1c7b6358))
* shrink conflate's street-name cache to cut peak heap ([#1184](https://github.com/brawer/osmdiffs/issues/1184)) ([1d1eacc](https://github.com/brawer/osmdiffs/commit/1d1eacc73a7737e562381ab8a33cae451c4d0e1e))


### 📚 Documentation

* measured disk use and timings of the v0.9.5–v0.9.8 weekly runs ([#1181](https://github.com/brawer/osmdiffs/issues/1181)) ([47d3de8](https://github.com/brawer/osmdiffs/commit/47d3de81638d166ddd80fdc2cbb0fb27da700877))

## [0.9.8](https://github.com/brawer/osmdiffs/compare/v0.9.7...v0.9.8) (2026-12-09)


### 🆕 Enhancements

* add an address column to conflated.parquet, with streets spelled as in OSM ([#1169](https://github.com/brawer/osmdiffs/issues/1169)) ([8726344](https://github.com/brawer/osmdiffs/commit/872634401275c2ea3ab1eed2f31c2e9e5074ef04))
* **edits:** suggest addr:street and addr:housenumber, off until a country is labelled ([#1170](https://github.com/brawer/osmdiffs/issues/1170)) ([075d0f1](https://github.com/brawer/osmdiffs/commit/075d0f15e731f933bd2e880931acb7d6851e9699))
* garbage-collect old releases in the public bucket ([a795923](https://github.com/brawer/osmdiffs/commit/a79592391431118983a40e7ae6402d9c54135235)), closes [#1164](https://github.com/brawer/osmdiffs/issues/1164)
* garbage-collect old releases without breaking open app sessions ([#1165](https://github.com/brawer/osmdiffs/issues/1165)) ([a795923](https://github.com/brawer/osmdiffs/commit/a79592391431118983a40e7ae6402d9c54135235))
* log the workdir's disk usage and its peak with every step ([#1168](https://github.com/brawer/osmdiffs/issues/1168)) ([f2623f7](https://github.com/brawer/osmdiffs/commit/f2623f7c6d84eb1be6952273a46db349a4a64654))
* OSM-ready AllThePlaces tags in conflated.pmtiles, and approved changes ([#1176](https://github.com/brawer/osmdiffs/issues/1176)) ([ff27904](https://github.com/brawer/osmdiffs/commit/ff27904277c1771a8c145cff6615445faa0b2ae5))
* suggest object:* addresses for street furniture ([#1178](https://github.com/brawer/osmdiffs/issues/1178)) ([2b9d109](https://github.com/brawer/osmdiffs/commit/2b9d109e46621c019f83177a774673d5e79ce613))


### 📚 Documentation

* record the street-name index's size on the planet ([#1167](https://github.com/brawer/osmdiffs/issues/1167)) ([850d028](https://github.com/brawer/osmdiffs/commit/850d028ea4dd09bff29835eaf694958c89b860a6))


### 🚧 Maintenance

* **ci:** Bump astral-sh/setup-uv from 10.4.0 to 10.4.2 ([#1171](https://github.com/brawer/osmdiffs/issues/1171)) ([4f6411b](https://github.com/brawer/osmdiffs/commit/4f6411b8eeeedd8bf76634708f4a2fcfa847019a))
* **ci:** Bump awalsh128/cache-apt-pkgs-action from 2.0.0 to 2.0.3 ([#1172](https://github.com/brawer/osmdiffs/issues/1172)) ([eb54f65](https://github.com/brawer/osmdiffs/commit/eb54f65f729761c805951c8ea859a1711e3ab9f6))
* **ci:** Bump EmbarkStudios/cargo-deny-action from 2.1.3 to 2.1.5 ([#1174](https://github.com/brawer/osmdiffs/issues/1174)) ([1569f97](https://github.com/brawer/osmdiffs/commit/1569f9740e114beb044847280b841aad92843137))
* **ci:** Bump taiki-e/install-action from 2.90.11 to 2.90.15 ([#1173](https://github.com/brawer/osmdiffs/issues/1173)) ([8d7ef14](https://github.com/brawer/osmdiffs/commit/8d7ef1485a1bbecc21e04b5bb1a5bf3825f4ef2f))

## [0.9.7](https://github.com/brawer/osmdiffs/compare/v0.9.6...v0.9.7) (2026-12-08)


### 🆕 Enhancements

* build a street-name index while importing OSM ([#1162](https://github.com/brawer/osmdiffs/issues/1162)) ([aed8b44](https://github.com/brawer/osmdiffs/commit/aed8b440584b76af379e71820c0c8f198251b938))
* count a large key's edits per grid cell in edits-by-key.zip ([#1157](https://github.com/brawer/osmdiffs/issues/1157)) ([9166de6](https://github.com/brawer/osmdiffs/commit/9166de6ec537a78533c58bf0ee962d7fd5c9f834))
* count edits per grid cell for the edits map ([#1156](https://github.com/brawer/osmdiffs/issues/1156)) ([e15346a](https://github.com/brawer/osmdiffs/commit/e15346a5b8851ff4ee77f5c90d0a0d6faa3d661f))
* **edits:** match recycling containers and suggest their materials and operators ([#1155](https://github.com/brawer/osmdiffs/issues/1155)) ([5d61da2](https://github.com/brawer/osmdiffs/commit/5d61da28d4a1d527f5e5437ce5b1e5968a357255))
* **edits:** suggest collection times of post boxes and parcel lockers ([#1154](https://github.com/brawer/osmdiffs/issues/1154)) ([ff95447](https://github.com/brawer/osmdiffs/commit/ff95447e82a90134509f07793739bd8002794048))
* give spiders a display name in edits-by-key index.json ([#1153](https://github.com/brawer/osmdiffs/issues/1153)) ([87f305e](https://github.com/brawer/osmdiffs/commit/87f305e467323af48d4a5dedd4cee93148ce0e84))
* match street names by libpostal phrases and number words ([#1161](https://github.com/brawer/osmdiffs/issues/1161)) ([466d285](https://github.com/brawer/osmdiffs/commit/466d2856dc026ed3a0880c324737a0f5b8503959))
* put the place's name on edits.pmtiles detail points ([#1151](https://github.com/brawer/osmdiffs/issues/1151)) ([853ee0f](https://github.com/brawer/osmdiffs/commit/853ee0fda3812f30c43742f38d4c01eeeccd88b1)), closes [#1148](https://github.com/brawer/osmdiffs/issues/1148)
* split one-line addresses into street and house number ([#1160](https://github.com/brawer/osmdiffs/issues/1160)) ([c37e1b4](https://github.com/brawer/osmdiffs/commit/c37e1b49b1e037964c8fde8c72d9a1a5e53a3b7f))


### 🐞 Bug Fixes

* **deps:** bump serde_json to 1.0.157 (RUSTSEC-2026-0649, -0650, -0659) ([#1163](https://github.com/brawer/osmdiffs/issues/1163)) ([3cc1f00](https://github.com/brawer/osmdiffs/commit/3cc1f003c2b36b32d2ed96be1ed810d59dec0810))
* **deps:** bump serde_json to 1.0.157 for RUSTSEC-2026-0649/0650/0659 ([3cc1f00](https://github.com/brawer/osmdiffs/commit/3cc1f003c2b36b32d2ed96be1ed810d59dec0810))


### 📚 Documentation

* plan for splitting AllThePlaces addresses into OSM address tags ([#1159](https://github.com/brawer/osmdiffs/issues/1159)) ([fe47ac6](https://github.com/brawer/osmdiffs/commit/fe47ac6c175967a032ebfe84e5072d1445605f02))


### 🚧 Maintenance

* stop Lint PR title from cancelling its own twin run ([#1150](https://github.com/brawer/osmdiffs/issues/1150)) ([0e3bfe7](https://github.com/brawer/osmdiffs/commit/0e3bfe79c5f5ff461d7e845bb913974d83909859))

## [0.9.6](https://github.com/brawer/osmdiffs/compare/v0.9.5...v0.9.6) (2026-12-06)


### 🆕 Enhancements

* **conflate:** located_in department stores for unmatched shops ([#1144](https://github.com/brawer/osmdiffs/issues/1144)) ([1551a1b](https://github.com/brawer/osmdiffs/commit/1551a1bafce6ccbc30362da1d6bc84d46d74611c))
* **edits:** add each source's fid to edits.parquet and edits.pmtiles ([#1139](https://github.com/brawer/osmdiffs/issues/1139)) ([432b8c5](https://github.com/brawer/osmdiffs/commit/432b8c51c0af1fdf357ad432f77693f97a1908da))
* **edits:** suggest materials and numbers of fountains ([#1147](https://github.com/brawer/osmdiffs/issues/1147)) ([0192448](https://github.com/brawer/osmdiffs/commit/0192448c8ae74fd8b6f7915c429f0e354c33c46c))
* **spider-stats:** add each spider's source file as atp_source_file ([#1145](https://github.com/brawer/osmdiffs/issues/1145)) ([2812016](https://github.com/brawer/osmdiffs/commit/28120167466f0d257d1f4c189b415e825dff2d1a))


### 🐞 Bug Fixes

* **edits:** create stores that are also postal partners ([#1142](https://github.com/brawer/osmdiffs/issues/1142)) ([a7a7711](https://github.com/brawer/osmdiffs/commit/a7a7711b7302defe685cf95a02c5db5cd1608390))
* **edits:** give unique ids to creates of spiders that repeat refs ([#1146](https://github.com/brawer/osmdiffs/issues/1146)) ([f8b6d75](https://github.com/brawer/osmdiffs/commit/f8b6d75d835094849eca9770cdcd94bd97b39f2a))
* **edits:** stop using [@source](https://github.com/source)_uri as source_url ([#1143](https://github.com/brawer/osmdiffs/issues/1143)) ([2eeeb6f](https://github.com/brawer/osmdiffs/commit/2eeeb6f98c9a982647dbba472c9e64a6949ee252))

## [0.9.5](https://github.com/brawer/osmdiffs/compare/v0.9.4...v0.9.5) (2026-12-05)


### 🆕 Enhancements

* **edits-tiles:** add camera correction and match links to the context layer ([#1135](https://github.com/brawer/osmdiffs/issues/1135)) ([517bf8c](https://github.com/brawer/osmdiffs/commit/517bf8c77f8b2168549a7834f06b8643d0c854f8))
* **edits-tiles:** show deletion candidates in the context layer ([#1133](https://github.com/brawer/osmdiffs/issues/1133)) ([704896d](https://github.com/brawer/osmdiffs/commit/704896db2739205123f200605b6229faefb86ebb))


### 🐞 Bug Fixes

* **pipeline:** warn when the edits step can't check spider health ([#1137](https://github.com/brawer/osmdiffs/issues/1137)) ([314662c](https://github.com/brawer/osmdiffs/commit/314662c8d256eba8c59b797e74806a5c252e0baa)), closes [#1124](https://github.com/brawer/osmdiffs/issues/1124)


### 📚 Documentation

* **edits-tiles:** measure the context links and positions on the planet ([#1136](https://github.com/brawer/osmdiffs/issues/1136)) ([71f4863](https://github.com/brawer/osmdiffs/commit/71f48637d14a894c649d46f3e9e574b3f30ebd04))


### 🚧 Maintenance

* **deps:** Bump rust from 1.100.0-alpine3.24 to 1.100.1-alpine3.24 ([#1132](https://github.com/brawer/osmdiffs/issues/1132)) ([6a4bc10](https://github.com/brawer/osmdiffs/commit/6a4bc10657b5d062421c29d1bfde1102a3b8f660))

## [0.9.4](https://github.com/brawer/osmdiffs/compare/v0.9.3...v0.9.4) (2026-12-03)


### 🆕 Enhancements

* **edits-by-key:** add spiders' context points, and tiles for the largest keys ([#1129](https://github.com/brawer/osmdiffs/issues/1129)) ([99e7805](https://github.com/brawer/osmdiffs/commit/99e7805cf57c73b8c981ca33819088fea5c2cbe3))
* **provenance:** record ATP run start and finish times in the BOM ([#1128](https://github.com/brawer/osmdiffs/issues/1128)) ([d7fde5c](https://github.com/brawer/osmdiffs/commit/d7fde5c7e6f673ea88f6ac6297d30aed3e4d26b1))
* **release:** name releases after when the AllThePlaces run finished ([#1118](https://github.com/brawer/osmdiffs/issues/1118)) ([4d1d6f3](https://github.com/brawer/osmdiffs/commit/4d1d6f3d64f15e20341d59c6722370909581482d))
* **release:** name releases after when the AllThePlaces run finished ([#1120](https://github.com/brawer/osmdiffs/issues/1120)) ([4d1d6f3](https://github.com/brawer/osmdiffs/commit/4d1d6f3d64f15e20341d59c6722370909581482d))


### 🐞 Bug Fixes

* **deps:** update yanked pin-project-lite and drop stale deny ignores ([#1131](https://github.com/brawer/osmdiffs/issues/1131)) ([5b086a2](https://github.com/brawer/osmdiffs/commit/5b086a20bd5de13f0dca1f170d8d7bd9a712a508))
* **edits-by-key:** don't stretch each key's bbox to the equator ([#1117](https://github.com/brawer/osmdiffs/issues/1117)) ([edfb755](https://github.com/brawer/osmdiffs/commit/edfb7559db83c3e63e534e248e575ac3622e4ee4))


### 📚 Documentation

* **edits-tiles:** measure starting the context layer below z10 ([#1127](https://github.com/brawer/osmdiffs/issues/1127)) ([82a5554](https://github.com/brawer/osmdiffs/commit/82a55543d4f416b38de79f6f201bf4e0584dccaa)), closes [#1111](https://github.com/brawer/osmdiffs/issues/1111)
* timings of the weekly runs with edits, and holiday weeks in the review ([#1125](https://github.com/brawer/osmdiffs/issues/1125)) ([9bb92fb](https://github.com/brawer/osmdiffs/commit/9bb92fbb9e63e9d44baa091466ac06897016494f))


### 🚧 Maintenance

* **ci:** Bump actions/create-github-app-token from 3.3.0 to 3.4.0 ([#1106](https://github.com/brawer/osmdiffs/issues/1106)) ([f5aae84](https://github.com/brawer/osmdiffs/commit/f5aae8470ce2990321ca9791b77da321db94cbe5))
* **ci:** Bump amannn/action-semantic-pull-request from 6.1.2 to 6.1.4 ([#1109](https://github.com/brawer/osmdiffs/issues/1109)) ([683f2c3](https://github.com/brawer/osmdiffs/commit/683f2c3543412966e345dee71fb72276e1d0c484))
* **ci:** Bump awalsh128/cache-apt-pkgs-action from 1.6.3 to 2.0.0 ([#1108](https://github.com/brawer/osmdiffs/issues/1108)) ([53b0c3c](https://github.com/brawer/osmdiffs/commit/53b0c3ce1c0a62b080a6bf40796dd8762df2b160))
* **ci:** Bump taiki-e/install-action from 2.90.8 to 2.90.11 ([#1107](https://github.com/brawer/osmdiffs/issues/1107)) ([7eb584b](https://github.com/brawer/osmdiffs/commit/7eb584b88ea3fa8892a974b61e5eceb8a41b4bb4))
* **ci:** Bump the codeql group across 1 directory with 3 updates ([#1105](https://github.com/brawer/osmdiffs/issues/1105)) ([372cfac](https://github.com/brawer/osmdiffs/commit/372cfac6e0710926f1212d51c622528f9ac2829e))
* run the PR title check on pull_request ([#1130](https://github.com/brawer/osmdiffs/issues/1130)) ([48a8249](https://github.com/brawer/osmdiffs/commit/48a824964bae125035ce55260a3427f0385279be))

## [0.9.3](https://github.com/brawer/osmdiffs/compare/v0.9.2...v0.9.3) (2026-12-02)


### 🆕 Enhancements

* apply the spider position gate for creates per country ([#1072](https://github.com/brawer/osmdiffs/issues/1072)) ([0895c6e](https://github.com/brawer/osmdiffs/commit/0895c6ee4562fd387ab1c4c00a623952f2803fb7))
* apply the spider position gate for creates per country ([#1104](https://github.com/brawer/osmdiffs/issues/1104)) ([0895c6e](https://github.com/brawer/osmdiffs/commit/0895c6ee4562fd387ab1c4c00a623952f2803fb7))
* color class and better icons for edits in the edits map ([#1101](https://github.com/brawer/osmdiffs/issues/1101)) ([3d15b88](https://github.com/brawer/osmdiffs/commit/3d15b881e3a68298d5ad435359be925d44601254))
* **conflate:** counters inside host stores, not creates of their own ([#1080](https://github.com/brawer/osmdiffs/issues/1080)) ([217a87c](https://github.com/brawer/osmdiffs/commit/217a87c2dc321298cc1820738469e11114202249)), closes [#1074](https://github.com/brawer/osmdiffs/issues/1074)
* **conflate:** located_in shopping malls for unmatched shops ([#1079](https://github.com/brawer/osmdiffs/issues/1079)) ([cde945f](https://github.com/brawer/osmdiffs/commit/cde945f49d478f522756c4c69799eb878e82be16))
* **conflate:** match ATMs and money transfer agents, suggest atm=yes and money_transfer on hosts ([#1084](https://github.com/brawer/osmdiffs/issues/1084)) ([f1f5d29](https://github.com/brawer/osmdiffs/commit/f1f5d299aded8304ad5f5996cede50f13e758f21))
* context layer in edits.pmtiles for features that led to no edit ([f84bcbc](https://github.com/brawer/osmdiffs/commit/f84bcbcacd6d88a4edad91612ac22f9d12fe2521))
* context layer in edits.pmtiles for features without edits ([#1103](https://github.com/brawer/osmdiffs/issues/1103)) ([f84bcbc](https://github.com/brawer/osmdiffs/commit/f84bcbcacd6d88a4edad91612ac22f9d12fe2521))
* **edits:** publish edits-by-key.zip for the map's filtered mode ([#1089](https://github.com/brawer/osmdiffs/issues/1089)) ([fbc3c0e](https://github.com/brawer/osmdiffs/commit/fbc3c0e5b86666b98dd7616c74e2e0713eb29811))
* **edits:** suggest atm:operator and atm:network on stores that host another bank's ATM ([#1088](https://github.com/brawer/osmdiffs/issues/1088)) ([3e6a363](https://github.com/brawer/osmdiffs/commit/3e6a363447633f9e93abd3a2f9ee2249c0ef217e))
* **edits:** suggest ATP's own atm=yes on shops, fuel stations and banks ([#1091](https://github.com/brawer/osmdiffs/issues/1091)) ([880f0d3](https://github.com/brawer/osmdiffs/commit/880f0d3cba8987d5e9f96cda34c458a60fcafcfc)), closes [#1086](https://github.com/brawer/osmdiffs/issues/1086)
* **edits:** suggest fuels and amenities of fuel stations ([#1099](https://github.com/brawer/osmdiffs/issues/1099)) ([d219868](https://github.com/brawer/osmdiffs/commit/d219868384e9fe91a483d747d508d0fbb8ac7209))
* **edits:** suggest the new brand of rebranded places ([#1100](https://github.com/brawer/osmdiffs/issues/1100)) ([55e1ab0](https://github.com/brawer/osmdiffs/commit/55e1ab0ae2882366f7dd7895583d9cf50582a73e))
* **matchers:** match bitcoin ATMs ([#1095](https://github.com/brawer/osmdiffs/issues/1095)) ([f1072d6](https://github.com/brawer/osmdiffs/commit/f1072d63c2d0de5263a6c266d71952ac70a4050e))
* **matchers:** match employment agencies like other offices ([#1092](https://github.com/brawer/osmdiffs/issues/1092)) ([b040232](https://github.com/brawer/osmdiffs/commit/b040232dd0680a4af4c4454e7cc79c6fe006b815))
* **matchers:** pair hotels with motels and resorts, hostels with restaurants ([#1076](https://github.com/brawer/osmdiffs/issues/1076)) ([86da803](https://github.com/brawer/osmdiffs/commit/86da803fd80fc72473b1df8bc6ede2297983f934)), closes [#1065](https://github.com/brawer/osmdiffs/issues/1065)
* **osm:** record which indexed features are members of ways or relations ([#1087](https://github.com/brawer/osmdiffs/issues/1087)) ([8a37a44](https://github.com/brawer/osmdiffs/commit/8a37a4450532ec898f60765133d98d54ff23af53))
* **spider-stats:** warn about spiders whose opening hours or contacts break ([#1081](https://github.com/brawer/osmdiffs/issues/1081)) ([424241e](https://github.com/brawer/osmdiffs/commit/424241e283b9d09ac77bfcc54b56abdcd19f7d7a))
* **tiles:** icons for edits.pmtiles from id-tagging-schema ([#1077](https://github.com/brawer/osmdiffs/issues/1077)) ([189c841](https://github.com/brawer/osmdiffs/commit/189c84114a0584e8d85e713c62a6960c95fdd8c6))
* **tiles:** publish edits.pmtiles, a map of edits.parquet ([#1070](https://github.com/brawer/osmdiffs/issues/1070)) ([9776885](https://github.com/brawer/osmdiffs/commit/977688563f3704bf06de379b92cc98c002ffa292))


### 🐞 Bug Fixes

* **conflate:** leave address words out of similar_osm name words ([#1064](https://github.com/brawer/osmdiffs/issues/1064)) ([2d83113](https://github.com/brawer/osmdiffs/commit/2d83113122dde4def941e2fb5b2365cd5a67f2f4))
* **edits:** leave worldcat out of creates ([#1075](https://github.com/brawer/osmdiffs/issues/1075)) ([06adad1](https://github.com/brawer/osmdiffs/commit/06adad1cf46b007d07120549b575a46746e7d8a1))
* **geometry:** antimeridian-aware bounding boxes for GEOGRAPHY statistics ([#1090](https://github.com/brawer/osmdiffs/issues/1090)) ([26c77a6](https://github.com/brawer/osmdiffs/commit/26c77a65298b3ac94604de5bc5ec8dd351ddf1ff)), closes [#701](https://github.com/brawer/osmdiffs/issues/701)


### 📚 Documentation

* **notes:** mark milestone 4 done and link the web app's icon issue ([#1078](https://github.com/brawer/osmdiffs/issues/1078)) ([ea34b8f](https://github.com/brawer/osmdiffs/commit/ea34b8f793f91021a6b0a27b2db2ac9d92c176ce))
* **notes:** plan a map of edit suggestions ([#1069](https://github.com/brawer/osmdiffs/issues/1069)) ([3d743f1](https://github.com/brawer/osmdiffs/commit/3d743f1c4342512db76b80845929afc3863ffb6a))
* **notes:** tentative design for remembering AllThePlaces across weeks ([#1094](https://github.com/brawer/osmdiffs/issues/1094)) ([d013e4f](https://github.com/brawer/osmdiffs/commit/d013e4f809efe6531b23f1103a2dd7638d0ce5ad))


### 🚧 Maintenance

* **deps:** Bump the cargo group with 57 updates ([#1098](https://github.com/brawer/osmdiffs/issues/1098)) ([0e7044c](https://github.com/brawer/osmdiffs/commit/0e7044cabb1760df199c7f7fb7491a504d25b439))
* **deps:** Bump the uv group in /scripts with 2 updates ([#1097](https://github.com/brawer/osmdiffs/issues/1097)) ([baf9c35](https://github.com/brawer/osmdiffs/commit/baf9c3576bacb8c80053fca7756bfdb4b20d3da3))

## [0.9.2](https://github.com/brawer/osmdiffs/compare/v0.9.1...v0.9.2) (2026-11-27)


### 🐞 Bug Fixes

* spill external-sort runs into one file ([#1062](https://github.com/brawer/osmdiffs/issues/1062)) ([35adc7a](https://github.com/brawer/osmdiffs/commit/35adc7a49bae0d997e2ce5c3b3cdd6b18cf0ec8a))

## [0.9.1](https://github.com/brawer/osmdiffs/compare/v0.9.0...v0.9.1) (2026-11-26)


### 🐞 Bug Fixes

* **edits:** keep make_edits heap independent of matched rows ([#1060](https://github.com/brawer/osmdiffs/issues/1060)) ([2e188aa](https://github.com/brawer/osmdiffs/commit/2e188aaa0dc755695a91b94ae6b559999e491b0f))
* **edits:** keep make_edits' heap independent of the matched rows ([2e188aa](https://github.com/brawer/osmdiffs/commit/2e188aaa0dc755695a91b94ae6b559999e491b0f)), closes [#1059](https://github.com/brawer/osmdiffs/issues/1059)


### 🚧 Maintenance

* **ci:** Bump astral-sh/setup-uv from 10.3.3 to 10.4.0 ([#1058](https://github.com/brawer/osmdiffs/issues/1058)) ([2713fdb](https://github.com/brawer/osmdiffs/commit/2713fdb5c98345f2ce200af6d2ede7261af934a4))
* **ci:** Bump EmbarkStudios/cargo-deny-action from 2.1.1 to 2.1.3 ([#1055](https://github.com/brawer/osmdiffs/issues/1055)) ([298ea73](https://github.com/brawer/osmdiffs/commit/298ea7313e3cebee319ccb82e29a27e0fb587948))
* **ci:** Bump ossf/scorecard-action from 2.5.0 to 2.6.0 ([#1057](https://github.com/brawer/osmdiffs/issues/1057)) ([95bf11a](https://github.com/brawer/osmdiffs/commit/95bf11a464faab0eef8dfce06d8260beeeb46d53))
* **ci:** Bump taiki-e/install-action from 2.90.4 to 2.90.8 ([#1056](https://github.com/brawer/osmdiffs/issues/1056)) ([ddb5fa5](https://github.com/brawer/osmdiffs/commit/ddb5fa50d851d470b1265a89b9ab53297f0e4076))
* **ci:** Bump the codeql group across 1 directory with 3 updates ([#1054](https://github.com/brawer/osmdiffs/issues/1054)) ([875f233](https://github.com/brawer/osmdiffs/commit/875f23351ffcfa7f6b0aff5cda0a3148594439bf))

## [0.9.0](https://github.com/brawer/osmdiffs/compare/v0.8.19...v0.9.0) (2026-11-25)


### ⚠ BREAKING CHANGES

* **edits:** remove suggest_edits and its tiles ([#1033](https://github.com/brawer/osmdiffs/issues/1033))
* drop most OSM tags from conflated detail features ([#1028](https://github.com/brawer/osmdiffs/issues/1028))
* **conflate:** `match.evidence.agreeing` in conflated.parquet is now `match.evidence.agreeing_tags`.
* **spider-stats:** split `invalid` into `no_geometry`, `bad_geometry` and `no_kind` ([#1013](https://github.com/brawer/osmdiffs/issues/1013))

### 🆕 Enhancements

* add osm:version to conflated detail features ([#1027](https://github.com/brawer/osmdiffs/issues/1027)) ([7afe925](https://github.com/brawer/osmdiffs/commit/7afe9259482d62dd80bd3b1229ff7d868495697b))
* **atp:** use older data for spiders that crashed or didn't finish ([#1023](https://github.com/brawer/osmdiffs/issues/1023)) ([448779a](https://github.com/brawer/osmdiffs/commit/448779a06520e7bb0bd743290023308bbf38b551))
* **conflate:** add atp.fetched.source_uri ([#1034](https://github.com/brawer/osmdiffs/issues/1034)) ([619ef00](https://github.com/brawer/osmdiffs/commit/619ef0035e58c1fd3a4637f9c5ca97daa5fe01ea))
* **conflate:** record all agreeing rules, and the tags that disagree ([#1022](https://github.com/brawer/osmdiffs/issues/1022)) ([a21af64](https://github.com/brawer/osmdiffs/commit/a21af64ea1599ced309bca4159ea33933f7dafb3))
* drop most OSM tags from conflated detail features ([#1028](https://github.com/brawer/osmdiffs/issues/1028)) ([1e09380](https://github.com/brawer/osmdiffs/commit/1e0938065c7443b12699d46364cdd96327446a84))
* **edits:** count new places per spider, and review spiders after each weekly run ([#1041](https://github.com/brawer/osmdiffs/issues/1041)) ([8159215](https://github.com/brawer/osmdiffs/commit/81592150a1dd9ed3140abad8ecfc2b0c1e584ef6))
* **edits:** new edits step writing edits.parquet ([#1036](https://github.com/brawer/osmdiffs/issues/1036)) ([2bbc499](https://github.com/brawer/osmdiffs/commit/2bbc4992b891170ec9647aac177728d240a413f6))
* **edits:** opening-hours modifies with a per-spider gate ([#1037](https://github.com/brawer/osmdiffs/issues/1037)) ([2297289](https://github.com/brawer/osmdiffs/commit/2297289b5220630effa5f10a6bffeb701a514caf))
* **edits:** propose new places that OSM lacks ([#1040](https://github.com/brawer/osmdiffs/issues/1040)) ([5393e52](https://github.com/brawer/osmdiffs/commit/5393e528037cde75ad4f544e1e2d2e464b0e0f3d))
* log how spiders changed since last week ([#1024](https://github.com/brawer/osmdiffs/issues/1024)) ([23cc39a](https://github.com/brawer/osmdiffs/commit/23cc39a336e9974b7161105d731f61feb84776f3))
* **matchers:** match insurance, estate agent, tax and financial advisor offices ([#1048](https://github.com/brawer/osmdiffs/issues/1048)) ([e253b4e](https://github.com/brawer/osmdiffs/commit/e253b4e3ae60ca0c47c53a252b22367f06c93e44))
* **matching:** match charge points, and hold back chargepoint ([#1014](https://github.com/brawer/osmdiffs/issues/1014)) ([f113935](https://github.com/brawer/osmdiffs/commit/f1139353147034b077db947d9b680b577bf61a20))
* **matching:** match parcel lockers ([#1030](https://github.com/brawer/osmdiffs/issues/1030)) ([64f6037](https://github.com/brawer/osmdiffs/commit/64f6037b92475c5b67dd9d47af5b167c0f2d1c33))
* **matching:** match postal partners to their host shop ([#1031](https://github.com/brawer/osmdiffs/issues/1031)) ([72b24ca](https://github.com/brawer/osmdiffs/commit/72b24ca78f08758bdcff6acbd749b48af08d52bf)), closes [#1016](https://github.com/brawer/osmdiffs/issues/1016)
* **matching:** prefer the POI candidate whose contact agrees ([#1053](https://github.com/brawer/osmdiffs/issues/1053)) ([d664d73](https://github.com/brawer/osmdiffs/commit/d664d737e3584409d4efec8407d4dfae73b3d91e))
* **spider-stats:** split `invalid` into `no_geometry`, `bad_geometry` and `no_kind` ([#1013](https://github.com/brawer/osmdiffs/issues/1013)) ([985392f](https://github.com/brawer/osmdiffs/commit/985392f9575819d299d817f39b4519c0556227c0))


### 🐞 Bug Fixes

* **deletion:** compare the main category, not only the match mask ([#1011](https://github.com/brawer/osmdiffs/issues/1011)) ([cad49f4](https://github.com/brawer/osmdiffs/commit/cad49f4d13fa5d4945cc571b7d41d4b13cbcc6f7))
* **deps:** update parquet and arrow to 60.2.0 for RUSTSEC-2026-0595 ([#1052](https://github.com/brawer/osmdiffs/issues/1052)) ([87c1014](https://github.com/brawer/osmdiffs/commit/87c1014cd10ed01bb02acfea852711088589862c))
* **deps:** update url to 2.5.9 for RUSTSEC-2026-0592 ([#1035](https://github.com/brawer/osmdiffs/issues/1035)) ([4752c56](https://github.com/brawer/osmdiffs/commit/4752c56d7ece463ac8f000c66840f59c2b93b44e))
* round coordinates when packing them into the coord table ([#1029](https://github.com/brawer/osmdiffs/issues/1029)) ([330af3c](https://github.com/brawer/osmdiffs/commit/330af3c41dae31a56915341bfd9bda93e22a36ff))


### 📚 Documentation

* **notes:** ideas for finding closed places with better precision ([#1039](https://github.com/brawer/osmdiffs/issues/1039)) ([7fa931f](https://github.com/brawer/osmdiffs/commit/7fa931f14921b9a90de75e1b0b6f34ec0d9477f1))
* **notes:** plan for edits.parquet ([#1032](https://github.com/brawer/osmdiffs/issues/1032)) ([d9af3cd](https://github.com/brawer/osmdiffs/commit/d9af3cd021cf0ec2fe26b991b6ed1a6a752bf0aa))
* **notes:** status of the edits.parquet plan, with PRs and evals ([#1043](https://github.com/brawer/osmdiffs/issues/1043)) ([ab64b0b](https://github.com/brawer/osmdiffs/commit/ab64b0b187dd5a2fb680aa7f2fcfad6564e7fbc4))


### 🚧 Maintenance

* **edits:** remove suggest_edits and its tiles ([#1033](https://github.com/brawer/osmdiffs/issues/1033)) ([b09bb70](https://github.com/brawer/osmdiffs/commit/b09bb707028cf7c108c7fc648b9ee2d2ca316679))

## [0.8.19](https://github.com/brawer/osmdiffs/compare/v0.8.18...v0.8.19) (2026-11-19)


### 🐞 Bug Fixes

* **download:** retry 404 for a file the server already served ([#1008](https://github.com/brawer/osmdiffs/issues/1008)) ([0d1fcbc](https://github.com/brawer/osmdiffs/commit/0d1fcbcf5f5af4d984b3b5022fd799fb9506b363)), closes [#1007](https://github.com/brawer/osmdiffs/issues/1007)

## [0.8.18](https://github.com/brawer/osmdiffs/compare/v0.8.17...v0.8.18) (2026-11-18)


### 🆕 Enhancements

* detect Google Maps camera coords and try a corrected position ([e7381b3](https://github.com/brawer/osmdiffs/commit/e7381b32b86e3e5aa9a17be7cbae9a611d3543bf))
* Detect Google Maps camera coords and try a corrected position ([#973](https://github.com/brawer/osmdiffs/issues/973)) ([e7381b3](https://github.com/brawer/osmdiffs/commit/e7381b32b86e3e5aa9a17be7cbae9a611d3543bf))
* **evidence:** normalize postcodes and split house numbers off addr:street ([#980](https://github.com/brawer/osmdiffs/issues/980)) ([6000d16](https://github.com/brawer/osmdiffs/commit/6000d168bc6871d9d74392d314ba8758fee4f427)), closes [#967](https://github.com/brawer/osmdiffs/issues/967)
* **matching:** allow for street abbreviations when comparing addresses ([#982](https://github.com/brawer/osmdiffs/issues/982)) ([8d08006](https://github.com/brawer/osmdiffs/commit/8d080063ca7fa193c20a1813a473cefccc2d0c21)), closes [#981](https://github.com/brawer/osmdiffs/issues/981)
* **matching:** count an agreeing street address as POI evidence ([#984](https://github.com/brawer/osmdiffs/issues/984)) ([d93b369](https://github.com/brawer/osmdiffs/commit/d93b369729f89d467e65af1c48457c609635adbc))
* **matching:** find the brand at the start of OSM names, with NSI names ([#996](https://github.com/brawer/osmdiffs/issues/996)) ([6953ead](https://github.com/brawer/osmdiffs/commit/6953ead3062b959b089f0179905bc68a6816ffe1))
* **matching:** match bike-share stations from GBFS feeds ([#987](https://github.com/brawer/osmdiffs/issues/987)) ([508836c](https://github.com/brawer/osmdiffs/commit/508836c2f0512289f87b396b3977f0610a474b9e))
* **matching:** match OSM features that still have a former brand ([#994](https://github.com/brawer/osmdiffs/issues/994)) ([8de6b39](https://github.com/brawer/osmdiffs/commit/8de6b393da28a91635f99b98e2d245c006b568f4))
* **matching:** match places by shared official IDs ([#986](https://github.com/brawer/osmdiffs/issues/986)) ([2542aa1](https://github.com/brawer/osmdiffs/commit/2542aa1eac827b618ccf691432fda8efb89bf9cf)), closes [#985](https://github.com/brawer/osmdiffs/issues/985)
* **spider-stats:** count deletion candidates matched by name ([#1002](https://github.com/brawer/osmdiffs/issues/1002)) ([97edaf0](https://github.com/brawer/osmdiffs/commit/97edaf0af8f2cd0ce4b410d00b7510f0a896b352)), closes [#1001](https://github.com/brawer/osmdiffs/issues/1001)
* **spider-stats:** count stacking by kind and brand, publish the most common opening_hours ([#979](https://github.com/brawer/osmdiffs/issues/979)) ([2af0378](https://github.com/brawer/osmdiffs/commit/2af0378184e87f1091799e390ea325f3f5e37d74)), closes [#975](https://github.com/brawer/osmdiffs/issues/975)
* **spider-stats:** kinds of opening_hours difference, and value quality per key ([#1003](https://github.com/brawer/osmdiffs/issues/1003)) ([4ccffb7](https://github.com/brawer/osmdiffs/commit/4ccffb7d09bdb781d87aac293c9e9457989a8ace)), closes [#1000](https://github.com/brawer/osmdiffs/issues/1000)
* **spider-stats:** name last week's file in the metadata ([#1004](https://github.com/brawer/osmdiffs/issues/1004)) ([6b20a55](https://github.com/brawer/osmdiffs/commit/6b20a55fdafbf4b4ed91694dc36f03416eb7bebe)), closes [#999](https://github.com/brawer/osmdiffs/issues/999)
* **tiles:** write the Google Maps camera correction into conflated.pmtiles ([#978](https://github.com/brawer/osmdiffs/issues/978)) ([f58bdb2](https://github.com/brawer/osmdiffs/commit/f58bdb2d67bd294e80aac7f888d568cd5eb273c5)), closes [#977](https://github.com/brawer/osmdiffs/issues/977)


### 🐞 Bug Fixes

* **atp:** Count operator and network IDs in the China datum vote ([#974](https://github.com/brawer/osmdiffs/issues/974)) ([7c089f8](https://github.com/brawer/osmdiffs/commit/7c089f8cc9e26531732da8921665dcd346d73c91))
* **atp:** Warn only about skipped history.json runs newer than the one used ([#964](https://github.com/brawer/osmdiffs/issues/964)) ([ad55f9e](https://github.com/brawer/osmdiffs/commit/ad55f9ecb271a014e7cc69fb221477723b1d7bea))
* **conflate:** never take trolley bays or car rentals as located_in hosts ([#969](https://github.com/brawer/osmdiffs/issues/969)) ([ee471e9](https://github.com/brawer/osmdiffs/commit/ee471e9831cf6f0d1fe2961e1ca0a020ad3fc875)), closes [#968](https://github.com/brawer/osmdiffs/issues/968)
* **deps:** upgrade to Rust 1.100.0 ([#976](https://github.com/brawer/osmdiffs/issues/976)) ([0eed8b5](https://github.com/brawer/osmdiffs/commit/0eed8b5deb0a4acd278e1d79d522550d5d7104c1))
* **memstats:** Leave reclaimable page cache out of the OOM warning ([#963](https://github.com/brawer/osmdiffs/issues/963)) ([b216073](https://github.com/brawer/osmdiffs/commit/b216073471b22f8f169241d38b092c4f86c03627))


### ⚡ Performance

* **tiles:** Stop conflated.pmtiles detail at z14 ([#956](https://github.com/brawer/osmdiffs/issues/956)) ([8fb31e2](https://github.com/brawer/osmdiffs/commit/8fb31e29d0441394ca082879ff4d6ecd57f96fc9))


### 📚 Documentation

* **notes:** add evaluation of street address comparison ([#983](https://github.com/brawer/osmdiffs/issues/983)) ([8a8f209](https://github.com/brawer/osmdiffs/commit/8a8f2093fddb79c0be76cfcd57104aaea8637f98))


### 🚧 Maintenance

* **ci:** Bump taiki-e/install-action from 2.90.3 to 2.90.4 ([#993](https://github.com/brawer/osmdiffs/issues/993)) ([492f84c](https://github.com/brawer/osmdiffs/commit/492f84c4c2ed5f2baf63774c7fbbb057d5e7056b))
* **deps:** Bump rust from 1.99.1-alpine3.23 to 1.100.0-alpine3.23 ([#972](https://github.com/brawer/osmdiffs/issues/972)) ([4e46e12](https://github.com/brawer/osmdiffs/commit/4e46e12718396d5f2a38bc734a88abbdcad5e598))
* **deps:** ignore unmaintained chrono advisory in cargo-deny ([#998](https://github.com/brawer/osmdiffs/issues/998)) ([c0e083e](https://github.com/brawer/osmdiffs/commit/c0e083e663f8be51535e5c4a2bf749d09278371a))
* take cargo-cyclonedx from stable Alpine 3.24 ([#1005](https://github.com/brawer/osmdiffs/issues/1005)) ([d6e663d](https://github.com/brawer/osmdiffs/commit/d6e663d8911b44153b7525e060f0b359eb5f2603)), closes [#556](https://github.com/brawer/osmdiffs/issues/556)

## [0.8.17](https://github.com/brawer/osmdiffs/compare/v0.8.16...v0.8.17) (2026-11-15)


### 🆕 Enhancements

* mirror pipeline.log records to stderr ([#958](https://github.com/brawer/osmdiffs/issues/958)) ([800250f](https://github.com/brawer/osmdiffs/commit/800250fa0c1528ed3e40dacc15cbb1cf1a6c752f))


### 🐞 Bug Fixes

* retry and resume input downloads after connection resets ([#961](https://github.com/brawer/osmdiffs/issues/961)) ([a859c8c](https://github.com/brawer/osmdiffs/commit/a859c8c1e6b51db785b9e9f3d973f06870b6f816))

## [0.8.16](https://github.com/brawer/osmdiffs/compare/v0.8.15...v0.8.16) (2026-11-14)


### 🆕 Enhancements

* add a never-dropped spider_cells layer to conflated.pmtiles ([#951](https://github.com/brawer/osmdiffs/issues/951)) ([dc36b16](https://github.com/brawer/osmdiffs/commit/dc36b16524d5f34c881c925c41212ea28f58f8db))
* add a trimmed bounding box per spider and brand to spider-stats ([#950](https://github.com/brawer/osmdiffs/issues/950)) ([c5e2722](https://github.com/brawer/osmdiffs/commit/c5e27224acfadae0172192d9084df3246b6ddafd))
* show deletion candidates in conflated.pmtiles ([#952](https://github.com/brawer/osmdiffs/issues/952)) ([8ff182d](https://github.com/brawer/osmdiffs/commit/8ff182d18f7b00d261eda63c26a4b460e2a53b5f))


### 📚 Documentation

* point remaining matching work at [#953](https://github.com/brawer/osmdiffs/issues/953) and [#954](https://github.com/brawer/osmdiffs/issues/954) ([#955](https://github.com/brawer/osmdiffs/issues/955)) ([8854bbc](https://github.com/brawer/osmdiffs/commit/8854bbc31ebd74ad5d8db827b8dd44034fe0aed7))
* spell OSMDiffs without a space in README ([#947](https://github.com/brawer/osmdiffs/issues/947)) ([542057d](https://github.com/brawer/osmdiffs/commit/542057de0c31fe6ebcad640487f7231e0f751087))

## [0.8.15](https://github.com/brawer/osmdiffs/compare/v0.8.14...v0.8.15) (2026-11-13)


### 🐞 Bug Fixes

* **conflate:** find more hosts for ATP features with `located_in` ([#945](https://github.com/brawer/osmdiffs/issues/945)) ([0fdd7a3](https://github.com/brawer/osmdiffs/commit/0fdd7a32801e9583e4d6f169a12e4b8908f94ad4))
* **conflate:** only accept stores as hosts found by `located_in` name ([#944](https://github.com/brawer/osmdiffs/issues/944)) ([24bfecc](https://github.com/brawer/osmdiffs/commit/24bfecc0777aa7f1fd55c1a04322ce67a9dc9fdc))
* **pipeline:** rebuild later steps' outputs when their inputs are newer ([#943](https://github.com/brawer/osmdiffs/issues/943)) ([e7ea0b8](https://github.com/brawer/osmdiffs/commit/e7ea0b86501c1f778e2ab83b1abab0e7cdfb5a28)), closes [#935](https://github.com/brawer/osmdiffs/issues/935)


### 🚧 Maintenance

* cover import_atp rebuilding alltheplaces.parquet when OSM is newer ([#941](https://github.com/brawer/osmdiffs/issues/941)) ([45f9bcb](https://github.com/brawer/osmdiffs/commit/45f9bcb3531a37256ff022e6b09af91ccbc94de6)), closes [#935](https://github.com/brawer/osmdiffs/issues/935)

## [0.8.14](https://github.com/brawer/osmdiffs/compare/v0.8.13...v0.8.14) (2026-11-12)


### 🆕 Enhancements

* **atp:** Count what happens to each spider's features ([#927](https://github.com/brawer/osmdiffs/issues/927)) ([9e97d97](https://github.com/brawer/osmdiffs/commit/9e97d97cf4cd8ff53ee6768df01cbb0a5ac8e3fa))
* **conflate:** add matcher diagnostics to the spider stats ([#937](https://github.com/brawer/osmdiffs/issues/937)) ([bfff083](https://github.com/brawer/osmdiffs/commit/bfff0835ba5ce5ae15d78b08e5145d4d47d2ce37))
* **conflate:** log memory on the sub-step done lines ([#938](https://github.com/brawer/osmdiffs/issues/938)) ([95d065d](https://github.com/brawer/osmdiffs/commit/95d065d37f63aa8e18f77d6d892049883c9965fa)), closes [#932](https://github.com/brawer/osmdiffs/issues/932)
* **osm:** Store each feature's country in the OSM index ([#934](https://github.com/brawer/osmdiffs/issues/934)) ([567e197](https://github.com/brawer/osmdiffs/commit/567e197d0a8b3566c9ef5517cd783a7ef61d4f52))
* **pipeline:** write and publish spider-stats.parquet ([#936](https://github.com/brawer/osmdiffs/issues/936)) ([1975d7a](https://github.com/brawer/osmdiffs/commit/1975d7ae13c444eeb84101762f8642e5db18da06))
* **spider-stats:** keep ATP's dataset attributes per spider ([#940](https://github.com/brawer/osmdiffs/issues/940)) ([21e71ea](https://github.com/brawer/osmdiffs/commit/21e71eaedd4b0c18e2be979abc81cb27500b9a05))
* **wikidata:** Count OSM features and names per brand ([#928](https://github.com/brawer/osmdiffs/issues/928)) ([9289cb8](https://github.com/brawer/osmdiffs/commit/9289cb85969ee459239feb030ca7deab9131fad8))


### 🐞 Bug Fixes

* **conflate:** treat stores inside their brand's OSM host as departments ([#939](https://github.com/brawer/osmdiffs/issues/939)) ([27db852](https://github.com/brawer/osmdiffs/commit/27db8522735e3952be6dbecd38b1a0291c3c9626))
* **edits:** Compare opening hours as weekly schedules ([#926](https://github.com/brawer/osmdiffs/issues/926)) ([88932dc](https://github.com/brawer/osmdiffs/commit/88932dc95b4219a4b49bd196dff5d8fd5551c11c))
* **edits:** Compare tag values as the matchers do ([#925](https://github.com/brawer/osmdiffs/issues/925)) ([c634ce2](https://github.com/brawer/osmdiffs/commit/c634ce2d09398ef506c9bd2a7d9afb7ea1660355))
* **tiles:** Keep every point at z13–15 in conflated.pmtiles ([#916](https://github.com/brawer/osmdiffs/issues/916)) ([fc40356](https://github.com/brawer/osmdiffs/commit/fc40356a6cfdba3a95cece06239ca384c18402d8))
* **tiles:** Keep every point at z13–15 in conflated.pmtiles ([#918](https://github.com/brawer/osmdiffs/issues/918)) ([fc40356](https://github.com/brawer/osmdiffs/commit/fc40356a6cfdba3a95cece06239ca384c18402d8))


### 📚 Documentation

* **atp:** Record unclear datum votes and their deletion candidates ([#919](https://github.com/brawer/osmdiffs/issues/919)) ([4811882](https://github.com/brawer/osmdiffs/commit/4811882d5d9b7dbbae3f2dfb0cb5ef8b45f5099a))
* **conflate:** Record production memory of local deletion coverage ([#915](https://github.com/brawer/osmdiffs/issues/915)) ([a444640](https://github.com/brawer/osmdiffs/commit/a444640441f1bf8865021b068dd8b07049982f9b))


### 🚧 Maintenance

* **ci:** Bump amannn/action-semantic-pull-request from 6.1.1 to 6.1.2 ([#922](https://github.com/brawer/osmdiffs/issues/922)) ([f44e0bf](https://github.com/brawer/osmdiffs/commit/f44e0bf37852934639d1941c000efe1ab43f702c))
* **ci:** Bump docker/login-action from 4.7.0 to 4.8.0 ([#923](https://github.com/brawer/osmdiffs/issues/923)) ([1416fdf](https://github.com/brawer/osmdiffs/commit/1416fdf2416c63796038651b817640f03019b2f0))
* **ci:** Bump taiki-e/install-action from 2.89.1 to 2.90.3 ([#921](https://github.com/brawer/osmdiffs/issues/921)) ([4fd2500](https://github.com/brawer/osmdiffs/commit/4fd2500c844681e0088e006e2656b7b83c9f1720))
* **ci:** Bump the codeql group across 1 directory with 3 updates ([#920](https://github.com/brawer/osmdiffs/issues/920)) ([aa50455](https://github.com/brawer/osmdiffs/commit/aa5045590e43329ac446162dfb8247068623f544))

## [0.8.13](https://github.com/brawer/osmdiffs/compare/v0.8.12...v0.8.13) (2026-11-09)


### 🆕 Enhancements

* **atp:** Convert Chinese GCJ-02 and BD-09 positions to WGS-84 ([#911](https://github.com/brawer/osmdiffs/issues/911)) ([41a80b3](https://github.com/brawer/osmdiffs/commit/41a80b30fd07d4833aef2c3a8e2e5b62e625f431))
* **conflate:** Add match column with relation, score and evidence ([#903](https://github.com/brawer/osmdiffs/issues/903)) ([8a822da](https://github.com/brawer/osmdiffs/commit/8a822da75a119381f0d4da8e088ea3f10e618173))
* **conflate:** Keep departments and located_in features off their host ([#904](https://github.com/brawer/osmdiffs/issues/904)) ([4d15288](https://github.com/brawer/osmdiffs/commit/4d15288f276bc51b719d360febc3c1b11d33fc62))
* **conflate:** Require local ATP coverage for deletion candidates ([#902](https://github.com/brawer/osmdiffs/issues/902)) ([3bc973e](https://github.com/brawer/osmdiffs/commit/3bc973e59830f9dae1ea66828082c3b8e8e3643a))
* **matchers:** Make POI matches one to one within a spider ([#901](https://github.com/brawer/osmdiffs/issues/901)) ([0adf9ef](https://github.com/brawer/osmdiffs/commit/0adf9ef8ea560f868b341b5fa3deeb8954936032))
* **tiles:** Show located_in rows as unmatched, linked to their host ([#905](https://github.com/brawer/osmdiffs/issues/905)) ([860051a](https://github.com/brawer/osmdiffs/commit/860051a48b7c1aba8b8a8375a240799f81c1c607))


### 📚 Documentation

* **production:** Record the first UpCloud run via kube-shim ([#899](https://github.com/brawer/osmdiffs/issues/899)) ([e64a8b9](https://github.com/brawer/osmdiffs/commit/e64a8b950d67f84ba437f292566d62aadad9b8b7))


### 🚧 Maintenance

* **deps:** Update indirect dependencies ([#914](https://github.com/brawer/osmdiffs/issues/914)) ([916a17d](https://github.com/brawer/osmdiffs/commit/916a17d03a69f89973a432e63f13801b3d04087d))
* **osm:** Regenerate iD tagging schema data from id-tagging-schema v7.3.0 ([#913](https://github.com/brawer/osmdiffs/issues/913)) ([ec71a8b](https://github.com/brawer/osmdiffs/commit/ec71a8bccda5291e0b58dc1e27ac97e54aa5c885))

## [0.8.12](https://github.com/brawer/osmdiffs/compare/v0.8.11...v0.8.12) (2026-11-07)


### 🆕 Enhancements

* **matchers:** Match features on their websites ([#896](https://github.com/brawer/osmdiffs/issues/896)) ([d57cb99](https://github.com/brawer/osmdiffs/commit/d57cb991aad0c49fe58363936cb227ccfeb72633))
* **matchers:** Tell brands by their website domains ([#893](https://github.com/brawer/osmdiffs/issues/893)) ([03329e3](https://github.com/brawer/osmdiffs/commit/03329e377b15b890c12a84a0efc08400e1fa72ea))
* try the located country for national-format OSM phones ([#891](https://github.com/brawer/osmdiffs/issues/891)) ([48370c0](https://github.com/brawer/osmdiffs/commit/48370c07f1754dc07459e664778e91e10fe4d0d1))


### 🐞 Bug Fixes

* **conflate:** Limit Swiss transit deletion candidates to its home area ([#897](https://github.com/brawer/osmdiffs/issues/897)) ([55a4595](https://github.com/brawer/osmdiffs/commit/55a4595b3985652c5198e8b803b211946427ac17))


### 📚 Documentation

* **notes:** Add eval-region baselines to the matching notes ([#895](https://github.com/brawer/osmdiffs/issues/895)) ([548f801](https://github.com/brawer/osmdiffs/commit/548f801a150e5d4b779554ce8428bb429bc0fe4d))
* **notes:** Pick regions for evaluating matching changes ([#894](https://github.com/brawer/osmdiffs/issues/894)) ([15858af](https://github.com/brawer/osmdiffs/commit/15858af9bbab7c4a2bef329fcba85405e5ae0cf7))

## [0.8.11](https://github.com/brawer/osmdiffs/compare/v0.8.10...v0.8.11) (2026-11-06)


### 🆕 Enhancements

* **matchers:** Match benches ([#887](https://github.com/brawer/osmdiffs/issues/887)) ([03e92ad](https://github.com/brawer/osmdiffs/commit/03e92ad1123a8cd829c1b24d83fd5b5d99c796b6))
* **matchers:** Match fire hydrants, public bookcases and bicycle parking ([#889](https://github.com/brawer/osmdiffs/issues/889)) ([3ae5d9c](https://github.com/brawer/osmdiffs/commit/3ae5d9cbaeac0de8f5440a26a3df979bd84f96af))
* **matchers:** Match waste baskets, fountains and toilets ([#890](https://github.com/brawer/osmdiffs/issues/890)) ([dd31fe9](https://github.com/brawer/osmdiffs/commit/dd31fe9c04fcf7964669b4bd81f67a7263c4f11e))

## [0.8.10](https://github.com/brawer/osmdiffs/compare/v0.8.9...v0.8.10) (2026-11-06)


### 🆕 Enhancements

* **matchers:** Match post boxes and defibrillators ([#885](https://github.com/brawer/osmdiffs/issues/885)) ([8097684](https://github.com/brawer/osmdiffs/commit/8097684e5409f465557472265aa7667ca00c82d7))


### 🚧 Maintenance

* **conflate:** Share the list of brand/network/operator Wikidata keys ([#883](https://github.com/brawer/osmdiffs/issues/883)) ([c7fa72d](https://github.com/brawer/osmdiffs/commit/c7fa72d6b38b0127687331bdae6b2b3084c8fcbe))

## [0.8.9](https://github.com/brawer/osmdiffs/compare/v0.8.8...v0.8.9) (2026-11-05)


### 🆕 Enhancements

* **conflate:** Emit OSM-only rows by brand name; match POIs by brand name ([#879](https://github.com/brawer/osmdiffs/issues/879)) ([c07c81b](https://github.com/brawer/osmdiffs/commit/c07c81b43c49d607879848af171c2976513cb7a9))
* **conflate:** Emit OSM-only rows for deletion candidates ([#876](https://github.com/brawer/osmdiffs/issues/876)) ([87c7dc2](https://github.com/brawer/osmdiffs/commit/87c7dc235b1f5ab10324123a4901e506b27d422e))
* **conflate:** Flag Swiss-style stops in Liechtenstein too ([#878](https://github.com/brawer/osmdiffs/issues/878)) ([8ca8f5a](https://github.com/brawer/osmdiffs/commit/8ca8f5a8b6679a7c01b640c9db142f2d514811c5))
* **matchers:** match stop names without their place or punctuation ([#881](https://github.com/brawer/osmdiffs/issues/881)) ([8ead196](https://github.com/brawer/osmdiffs/commit/8ead196fff31dfde50002c9fef54e5ac3f66c819))
* **matchers:** read track numbers from ref when local_ref is missing ([#882](https://github.com/brawer/osmdiffs/issues/882)) ([dd0ec38](https://github.com/brawer/osmdiffs/commit/dd0ec386ad192b2e3da7ff0c6ce562f6d02f80e1))


### 🚧 Maintenance

* **ci:** Bump actions/create-github-app-token from 3.2.0 to 3.3.0 ([#875](https://github.com/brawer/osmdiffs/issues/875)) ([18f4b8f](https://github.com/brawer/osmdiffs/commit/18f4b8f6d819191cef40e1ada3da8aa6d1871543))
* **ci:** Bump astral-sh/setup-uv from 10.3.0 to 10.3.3 ([#874](https://github.com/brawer/osmdiffs/issues/874)) ([9a6368a](https://github.com/brawer/osmdiffs/commit/9a6368a8cf0a6c08497d24cba5f6d9d9cc499a4d))
* **ci:** Bump taiki-e/install-action from 2.88.0 to 2.89.1 ([#873](https://github.com/brawer/osmdiffs/issues/873)) ([ce64c28](https://github.com/brawer/osmdiffs/commit/ce64c28ee35476ed9844b35780990ce585ccede2))
* **deps:** Bump the uv group in /scripts with 3 updates ([#871](https://github.com/brawer/osmdiffs/issues/871)) ([ca4d24a](https://github.com/brawer/osmdiffs/commit/ca4d24a6910b85782ebc20e733ed334e16346b6a))

## [0.8.8](https://github.com/brawer/osmdiffs/compare/v0.8.7...v0.8.8) (2026-10-31)


### 🆕 Enhancements

* add importance column to conflated.parquet ([#853](https://github.com/brawer/osmdiffs/issues/853)) ([2d017a2](https://github.com/brawer/osmdiffs/commit/2d017a232c89e4da7df7b664c3a4bab5d33da554))
* collect brand Wikidata IDs from OSM as well as ATP ([#847](https://github.com/brawer/osmdiffs/issues/847)) ([d87e4b8](https://github.com/brawer/osmdiffs/commit/d87e4b85634e007948f45a3cdd80932dc01daa03))
* compute denylist of ATP switchboard phone numbers ([#844](https://github.com/brawer/osmdiffs/issues/844)) ([b1ef57f](https://github.com/brawer/osmdiffs/commit/b1ef57feec311433b5f58cd4141133aed6fc8bbd))
* compute nondescript email addresses from AllThePlaces ([#846](https://github.com/brawer/osmdiffs/issues/846)) ([b38b49e](https://github.com/brawer/osmdiffs/commit/b38b49e8773f03da72f2643e84919e8e410f0c16))
* compute OSMViews ranks for AllThePlaces locations ([#851](https://github.com/brawer/osmdiffs/issues/851)) ([6e383c4](https://github.com/brawer/osmdiffs/commit/6e383c44ec6e0d7423b35661f125fae342de3cc8))
* compute QRank quantiles for brand Wikidata IDs ([#848](https://github.com/brawer/osmdiffs/issues/848)) ([e1b6a99](https://github.com/brawer/osmdiffs/commit/e1b6a99365742371f1830c44c0fe3e091ab2daac))
* **conflate:** match transit features one to one within a spider ([#864](https://github.com/brawer/osmdiffs/issues/864)) ([0343aae](https://github.com/brawer/osmdiffs/commit/0343aaeca73fd9c3255de0fecb3a5ff4e64008ee))
* **matchers:** match by phone number and email address ([#850](https://github.com/brawer/osmdiffs/issues/850)) ([ca68536](https://github.com/brawer/osmdiffs/commit/ca68536ffc39e43b837a450f8e6cb138ef800863))
* **matchers:** match public transport stops, platforms and tracks ([#863](https://github.com/brawer/osmdiffs/issues/863)) ([4093e8b](https://github.com/brawer/osmdiffs/commit/4093e8ba7ae3d41a4f1df3c9db1ba88b1f2a2b39))
* **matchers:** split MatchMask into category and modifier bits, add importance ([#852](https://github.com/brawer/osmdiffs/issues/852)) ([e3bcdd9](https://github.com/brawer/osmdiffs/commit/e3bcdd94a7cb537adb1dfd19e61fefa67bbba4d6))
* **tiles:** show the most important places at coarse zooms ([#854](https://github.com/brawer/osmdiffs/issues/854)) ([2f85f6d](https://github.com/brawer/osmdiffs/commit/2f85f6d6a6f7b9eb6e3e3ae35bf7e104ae543338))


### 🐞 Bug Fixes

* **deps:** bump tokio to 1.54.1 for RUSTSEC-2026-0386 ([#849](https://github.com/brawer/osmdiffs/issues/849)) ([8eab159](https://github.com/brawer/osmdiffs/commit/8eab159dc851a8ef012148e420f7d0b967914a56))
* **deps:** bump zstd crates for RUSTSEC-2026-0410 ([#869](https://github.com/brawer/osmdiffs/issues/869)) ([a44b9be](https://github.com/brawer/osmdiffs/commit/a44b9bea6db8f00e1e70a3e688a049a35c7a1cd7))
* **deps:** bump zstd crates for RUSTSEC-2026-0410 and related advisories ([a44b9be](https://github.com/brawer/osmdiffs/commit/a44b9bea6db8f00e1e70a3e688a049a35c7a1cd7))
* **deps:** upgrade to Rust 1.99.1 and bump dependencies ([#870](https://github.com/brawer/osmdiffs/issues/870)) ([aedffd7](https://github.com/brawer/osmdiffs/commit/aedffd7403f831b903da891a0c80cd10f3d4329b))
* **matchers:** match multi-valued brand:wikidata tags ([#842](https://github.com/brawer/osmdiffs/issues/842)) ([e883f63](https://github.com/brawer/osmdiffs/commit/e883f63d6738a717c40140b161e8411029b06581))
* **matchers:** treat bike-share stations as street furniture ([#843](https://github.com/brawer/osmdiffs/issues/843)) ([c298614](https://github.com/brawer/osmdiffs/commit/c298614fcf556592b63bc7803476ef0550508d43))


### 📚 Documentation

* add design note on merging ranks into importance ([#855](https://github.com/brawer/osmdiffs/issues/855)) ([0706845](https://github.com/brawer/osmdiffs/commit/07068458951438299215068ed013c3f6140adc2c))
* list protoc as a build prerequisite in CONTRIBUTING.md ([#840](https://github.com/brawer/osmdiffs/issues/840)) ([5eb4d45](https://github.com/brawer/osmdiffs/commit/5eb4d454478b9edf3a6597c3593c1cf28127ef23))
* **outputs:** add Windows download instructions ([#865](https://github.com/brawer/osmdiffs/issues/865)) ([d436fd4](https://github.com/brawer/osmdiffs/commit/d436fd40d505cecfc0c2a5c33d5b64fd34098df4))


### 🚧 Maintenance

* **ci:** Bump actions/download-artifact from 8.0.1 to 8.0.2 ([#857](https://github.com/brawer/osmdiffs/issues/857)) ([4ccc765](https://github.com/brawer/osmdiffs/commit/4ccc76596cf94a68bd5b5922677400f79e9159ac))
* **ci:** Bump docker/login-action from 4.6.0 to 4.7.0 ([#859](https://github.com/brawer/osmdiffs/issues/859)) ([9968e32](https://github.com/brawer/osmdiffs/commit/9968e32ea33fc98c71ac0a344cd1ad7d528763cc))
* **ci:** Bump Swatinem/rust-cache from 2.9.2 to 2.9.3 ([#860](https://github.com/brawer/osmdiffs/issues/860)) ([fb35a43](https://github.com/brawer/osmdiffs/commit/fb35a439148ba3dbd1f522c10b1b7faf548fd2f4))
* **ci:** Bump taiki-e/install-action from 2.87.27 to 2.88.0 ([#858](https://github.com/brawer/osmdiffs/issues/858)) ([d1bd3c7](https://github.com/brawer/osmdiffs/commit/d1bd3c79165c01e6287c5cd0b73bb2266e814a5e))
* **ci:** Bump the codeql group with 3 updates ([#856](https://github.com/brawer/osmdiffs/issues/856)) ([684150a](https://github.com/brawer/osmdiffs/commit/684150aad1a4b2df5dafc871ad88268e4983e96c))
* embed dependency list with cargo-auditable ([#861](https://github.com/brawer/osmdiffs/issues/861)) ([373eeca](https://github.com/brawer/osmdiffs/commit/373eecaddda9693a344b08d13331a93630e91ed4))
* rename phone denylist to nondescript phones ([#845](https://github.com/brawer/osmdiffs/issues/845)) ([f30f130](https://github.com/brawer/osmdiffs/commit/f30f13044d442cb2a2713d7a83b1891bbd9eb533))

## [0.8.7](https://github.com/brawer/osmdiffs/compare/v0.8.6...v0.8.7) (2026-10-23)


### 🐞 Bug Fixes

* **deps:** Bump rustls and webpki crates for security advisories ([#839](https://github.com/brawer/osmdiffs/issues/839)) ([d19072c](https://github.com/brawer/osmdiffs/commit/d19072c41f40d191be55f3b21f0e7b8a13ae62bc))
* drop resource type from datapackage.json ([6b40600](https://github.com/brawer/osmdiffs/commit/6b40600fc835717289a7ca4acde371ef032f4c83))
* **pipeline:** Drop resource type from datapackage.json ([#838](https://github.com/brawer/osmdiffs/issues/838)) ([6b40600](https://github.com/brawer/osmdiffs/commit/6b40600fc835717289a7ca4acde371ef032f4c83))


### 🚧 Maintenance

* **ci:** Bump actions/upload-artifact from 7.0.1 to 7.0.2 ([#832](https://github.com/brawer/osmdiffs/issues/832)) ([0fb543e](https://github.com/brawer/osmdiffs/commit/0fb543eb03635b96fac99998cb59aa6aa0ea9209))
* **ci:** Bump astral-sh/setup-uv from 10.2.0 to 10.3.0 ([#835](https://github.com/brawer/osmdiffs/issues/835)) ([12e7e77](https://github.com/brawer/osmdiffs/commit/12e7e77a61efb769f6d24725898f644a1fa9e639))
* **ci:** Bump ossf/scorecard-action from 2.4.4 to 2.5.0 ([#833](https://github.com/brawer/osmdiffs/issues/833)) ([a4e45af](https://github.com/brawer/osmdiffs/commit/a4e45af9db55e7a93578efba72ae78f4fdb5380f))
* **ci:** Bump taiki-e/install-action from 2.87.21 to 2.87.24 ([#827](https://github.com/brawer/osmdiffs/issues/827)) ([5a34868](https://github.com/brawer/osmdiffs/commit/5a348681103360e948abb15664554a165caee912))
* **ci:** Bump taiki-e/install-action from 2.87.24 to 2.87.27 ([#836](https://github.com/brawer/osmdiffs/issues/836)) ([6169d3b](https://github.com/brawer/osmdiffs/commit/6169d3bffaecbe2add714fbdb82051a1016bc7b5))
* **ci:** Bump the codeql group across 1 directory with 3 updates ([#834](https://github.com/brawer/osmdiffs/issues/834)) ([8238469](https://github.com/brawer/osmdiffs/commit/823846993b798e7c327f970f0dee040024359cec))
* **deps:** Bump rust from 1.98.1-alpine3.23 to 1.99.0-alpine3.23 ([#828](https://github.com/brawer/osmdiffs/issues/828)) ([41af560](https://github.com/brawer/osmdiffs/commit/41af560852f6f27f0c481439b180aa33394c8de5))
* **deps:** Bump rust from 1.99.0-alpine3.23 to 1.99.1-alpine3.23 ([#837](https://github.com/brawer/osmdiffs/issues/837)) ([9cecbaa](https://github.com/brawer/osmdiffs/commit/9cecbaa6318ebb34d7d262d6790c1ba435933205))
* **pipeline:** Fetch all inputs up front, in parallel ([#831](https://github.com/brawer/osmdiffs/issues/831)) ([6d5402c](https://github.com/brawer/osmdiffs/commit/6d5402c539eb9f0d49ec46c4568d3384818805a4)), closes [#830](https://github.com/brawer/osmdiffs/issues/830)

## [0.8.6](https://github.com/brawer/osmdiffs/compare/v0.8.5...v0.8.6) (2026-10-05)


### 📚 Documentation

* add learnings from a real Infomaniak Kubernetes run ([#817](https://github.com/brawer/osmdiffs/issues/817)) ([cd4cb88](https://github.com/brawer/osmdiffs/commit/cd4cb8883aee0fb576fa3b977f8af8d0243cce5b))
* mark osmdiffs.brawer.ch as the final hostname ([#818](https://github.com/brawer/osmdiffs/issues/818)) ([8af7c1f](https://github.com/brawer/osmdiffs/commit/8af7c1feb4460f2440dcd5499ba25c80c7036579))
* note the image runs as UID 1000 ([#812](https://github.com/brawer/osmdiffs/issues/812)) ([bf80100](https://github.com/brawer/osmdiffs/commit/bf8010053b55877523215c52e2b25bc8184dccfb))


### 🚧 Maintenance

* **ci:** Bump astral-sh/setup-uv from 10.0.1 to 10.1.0 ([#816](https://github.com/brawer/osmdiffs/issues/816)) ([426560a](https://github.com/brawer/osmdiffs/commit/426560aad6ca18d00937bf0c555189c991832cfc))
* **ci:** Bump astral-sh/setup-uv from 10.1.0 to 10.2.0 ([#823](https://github.com/brawer/osmdiffs/issues/823)) ([951e1b5](https://github.com/brawer/osmdiffs/commit/951e1b50dc0949f5fb732a6b502b9166de2efcfd))
* **ci:** Bump taiki-e/install-action from 2.87.8 to 2.87.21 ([#821](https://github.com/brawer/osmdiffs/issues/821)) ([2826a36](https://github.com/brawer/osmdiffs/commit/2826a3628ba15fbdc00e768e32735d09c039fabe))
* **ci:** Bump the codeql group with 3 updates ([#814](https://github.com/brawer/osmdiffs/issues/814)) ([c6c4ca5](https://github.com/brawer/osmdiffs/commit/c6c4ca5b5d6b3e62b4d17f3b9b7890b89ef24e8e))
* **ci:** Bump the codeql group with 3 updates ([#820](https://github.com/brawer/osmdiffs/issues/820)) ([d7bad60](https://github.com/brawer/osmdiffs/commit/d7bad60e3fb0887c21e171c1ae9cdd5011b657d3))
* **ci:** Bump the codeql group with 3 updates ([#822](https://github.com/brawer/osmdiffs/issues/822)) ([ad2a1ae](https://github.com/brawer/osmdiffs/commit/ad2a1aea2b7a7c000697f26685879502ff505a1f))
* **deps:** Bump boto3 from 1.43.89 to 1.43.103 in /scripts in the uv group ([#824](https://github.com/brawer/osmdiffs/issues/824)) ([75b4c16](https://github.com/brawer/osmdiffs/commit/75b4c162c4eeafb41475cc6d18361e64e26308ab))
* **deps:** Bump boto3 in /scripts in the uv group ([75b4c16](https://github.com/brawer/osmdiffs/commit/75b4c162c4eeafb41475cc6d18361e64e26308ab))
* **deps:** Bump rust from 1.98.0-alpine3.23 to 1.98.1-alpine3.23 ([#819](https://github.com/brawer/osmdiffs/issues/819)) ([d571233](https://github.com/brawer/osmdiffs/commit/d571233524f45c0449b06d9cdc9e69ead7ceb308))
* **deps:** Bump the cargo group with 55 updates ([#825](https://github.com/brawer/osmdiffs/issues/825)) ([1151d82](https://github.com/brawer/osmdiffs/commit/1151d82de7c99fa8f507f36f001f8f4e8db5dcd8))
* **deps:** Bump urllib3 from 2.7.0 to 2.8.0 in /scripts ([#826](https://github.com/brawer/osmdiffs/issues/826)) ([8a7d50d](https://github.com/brawer/osmdiffs/commit/8a7d50d726c41d4f912f10a3afa8f65366fae697))

## [0.8.5](https://github.com/brawer/osmdiffs/compare/v0.8.4...v0.8.5) (2026-09-15)


### 🐞 Bug Fixes

* **deps:** bump rustls to 0.23.45, fixing RUSTSEC-2026-0285 ([#811](https://github.com/brawer/osmdiffs/issues/811)) ([c20d695](https://github.com/brawer/osmdiffs/commit/c20d6958bc6d15e1d94dabbe00c9f070aa45b66d))
* give every osm.prune/osm.assemble stage a real staleness check ([#809](https://github.com/brawer/osmdiffs/issues/809)) ([75c2460](https://github.com/brawer/osmdiffs/commit/75c2460463e060563f9a54f2543a3a6dea9ee869))


### 📚 Documentation

* point at brawer.ch, drop staging-domain language ([#808](https://github.com/brawer/osmdiffs/issues/808)) ([e83fbe2](https://github.com/brawer/osmdiffs/commit/e83fbe27f7bb289550c42e3e7f7ccc9d143e6852))

## [0.8.4](https://github.com/brawer/osmdiffs/compare/v0.8.3...v0.8.4) (2026-09-13)


### 🆕 Enhancements

* draw the ATP↔OSM connector line in conflated.pmtiles at high zoom ([#775](https://github.com/brawer/osmdiffs/issues/775)) ([#778](https://github.com/brawer/osmdiffs/issues/778)) ([2f082b3](https://github.com/brawer/osmdiffs/commit/2f082b31bca648907b46c5dc4713171518c2cf7d))
* minimal conflated-overview tiles; full-tag detail for unmatched too ([#783](https://github.com/brawer/osmdiffs/issues/783)) ([f91715f](https://github.com/brawer/osmdiffs/commit/f91715f76f8b1e1dc11e465d2e2d79b5acd85838))
* **pipeline:** make conflated.parquet + provenance BOM reproducible ([#792](https://github.com/brawer/osmdiffs/issues/792)) ([344746d](https://github.com/brawer/osmdiffs/commit/344746d9a2b98bafffdf02cd644c828a139daa74)), closes [#791](https://github.com/brawer/osmdiffs/issues/791)
* **pipeline:** normalise --run_id instead of rejecting unsafe values ([#795](https://github.com/brawer/osmdiffs/issues/795)) ([892c4cc](https://github.com/brawer/osmdiffs/commit/892c4cc34f5f3892f3d3eb3084c240f93308305d)), closes [#791](https://github.com/brawer/osmdiffs/issues/791)
* **publish:** dated /data/ uploads + Frictionless datapackage.json ([#794](https://github.com/brawer/osmdiffs/issues/794)) ([8bafa02](https://github.com/brawer/osmdiffs/commit/8bafa02e54e8c3a6f08e10dd17da0c784856554d))
* render conflated.parquet into its own PMTiles archive ([#709](https://github.com/brawer/osmdiffs/issues/709)) ([#777](https://github.com/brawer/osmdiffs/issues/777)) ([3b443b4](https://github.com/brawer/osmdiffs/commit/3b443b43ddcaa932add4218a2dfb0c8d9570d256))


### 📚 Documentation

* document temporary download location for current output ([#772](https://github.com/brawer/osmdiffs/issues/772)) ([d7ccbd5](https://github.com/brawer/osmdiffs/commit/d7ccbd5608d9f5895ebb3801a82545a0bdbe4173))
* record the /data/ edge-caching contract for the Bunny CDN ([#790](https://github.com/brawer/osmdiffs/issues/790)) ([e8f5548](https://github.com/brawer/osmdiffs/commit/e8f55487e1b79f6968ab34f588dff48ac8984ed7))
* split documentation index by audience ([#773](https://github.com/brawer/osmdiffs/issues/773)) ([0dcbf50](https://github.com/brawer/osmdiffs/commit/0dcbf50c3b649c1e5e336773a9bac7323f73d957))
* turn pipeline diagram's processing steps into real boxes ([#774](https://github.com/brawer/osmdiffs/issues/774)) ([98dbf86](https://github.com/brawer/osmdiffs/commit/98dbf86daf0c2f8e65a0b6da5cbc7134ba627bc4))


### 🚧 Maintenance

* **ci:** Bump taiki-e/install-action from 2.86.2 to 2.86.6 ([#771](https://github.com/brawer/osmdiffs/issues/771)) ([3e6b3ab](https://github.com/brawer/osmdiffs/commit/3e6b3ab056de91afb71af1a1ef991c5f5bf939fa))
* **ci:** Bump taiki-e/install-action from 2.86.6 to 2.87.7 ([#789](https://github.com/brawer/osmdiffs/issues/789)) ([0ecc40d](https://github.com/brawer/osmdiffs/commit/0ecc40d9932f4772e218ea413cf8c413dba313db))
* **ci:** Bump taiki-e/install-action from 2.87.7 to 2.87.8 ([#800](https://github.com/brawer/osmdiffs/issues/800)) ([466c296](https://github.com/brawer/osmdiffs/commit/466c2964f5c6250db50bdd82274abfdd47afc7f0))
* **ci:** Bump the codeql group with 3 updates ([#770](https://github.com/brawer/osmdiffs/issues/770)) ([f66f02b](https://github.com/brawer/osmdiffs/commit/f66f02b289440be5db0efd2b60fc4e2475f6a41e))
* **ci:** Bump the codeql group with 3 updates ([#786](https://github.com/brawer/osmdiffs/issues/786)) ([414f64b](https://github.com/brawer/osmdiffs/commit/414f64b4bfc0a1a1f658720baf93c171010d4978))
* **deps:** Bump boto3 from 1.43.75 to 1.43.83 in /scripts in the uv group ([#784](https://github.com/brawer/osmdiffs/issues/784)) ([e69ec8b](https://github.com/brawer/osmdiffs/commit/e69ec8b266713ebed4f6bd1615992bdec3629f18))
* **deps:** Bump boto3 from 1.43.83 to 1.43.89 in /scripts in the uv group ([#799](https://github.com/brawer/osmdiffs/issues/799)) ([b1f750a](https://github.com/brawer/osmdiffs/commit/b1f750a82ff0a5bfa3780783e6fcef408f62f70e))
* **deps:** Bump boto3 in /scripts in the uv group ([b1f750a](https://github.com/brawer/osmdiffs/commit/b1f750a82ff0a5bfa3780783e6fcef408f62f70e))
* **deps:** Bump boto3 in /scripts in the uv group ([e69ec8b](https://github.com/brawer/osmdiffs/commit/e69ec8b266713ebed4f6bd1615992bdec3629f18))
* **deps:** bump chacha20 0.10.1 -&gt; 0.10.2 (yanked) ([#782](https://github.com/brawer/osmdiffs/issues/782)) ([c2f8abe](https://github.com/brawer/osmdiffs/commit/c2f8abe33bee2bea80ef0e86b529bf6faf2a8a8c))
* **deps:** Bump the cargo group across 1 directory with 34 updates ([#805](https://github.com/brawer/osmdiffs/issues/805)) ([81d0152](https://github.com/brawer/osmdiffs/commit/81d01522e03b9c46225070a3764d23971caf8420))
* **deps:** Bump the cargo group with 21 updates ([#785](https://github.com/brawer/osmdiffs/issues/785)) ([3d19965](https://github.com/brawer/osmdiffs/commit/3d19965bb6811a53d930bec413ee5a8572bc8066))
* ignore .DS_Store ([#798](https://github.com/brawer/osmdiffs/issues/798)) ([ce7c5c1](https://github.com/brawer/osmdiffs/commit/ce7c5c19bb9a3d4476226ae49a7c4716d2a2533e))
* merge conflated tile extraction into one scan ([#780](https://github.com/brawer/osmdiffs/issues/780)) ([14027d1](https://github.com/brawer/osmdiffs/commit/14027d1ec438c0660f7e61c1b240d947d79bf909))
* re-vendor osm-testdata grid at 98a9b32, drop redundant unit test ([#781](https://github.com/brawer/osmdiffs/issues/781)) ([53393d4](https://github.com/brawer/osmdiffs/commit/53393d46e8a1937db1d87d9794e95b0548caf771))
* **release:** adopt release-please for version bumps and CHANGELOG.md ([#806](https://github.com/brawer/osmdiffs/issues/806)) ([0a3ab6a](https://github.com/brawer/osmdiffs/commit/0a3ab6a89822b6f7334365b1fa66a05f3adc3330))
* rename crate and binary osm-diffs -&gt; osmdiffs ([1fe3f31](https://github.com/brawer/osmdiffs/commit/1fe3f3135e547c59ee06f9d8119be03fcb140f4f))
* rename crate and binary osm-diffs → osmdiffs ([#803](https://github.com/brawer/osmdiffs/issues/803)) ([1fe3f31](https://github.com/brawer/osmdiffs/commit/1fe3f3135e547c59ee06f9d8119be03fcb140f4f))
* **sbom:** merge tippecanoe.jq/tile-join.jq into one template ([#779](https://github.com/brawer/osmdiffs/issues/779)) ([d265328](https://github.com/brawer/osmdiffs/commit/d26532873f1ada87b12d1f40b83d6a3980af53e0))
* **tables:** dedupe encode_wkb in geometry tables ([#706](https://github.com/brawer/osmdiffs/issues/706)) ([#797](https://github.com/brawer/osmdiffs/issues/797)) ([cdfba0f](https://github.com/brawer/osmdiffs/commit/cdfba0f59d6e56b71311677004b1f8a9d8e7f519))
* **tables:** use crate::geometry::encode_wkb in geometry tables ([#706](https://github.com/brawer/osmdiffs/issues/706)) ([cdfba0f](https://github.com/brawer/osmdiffs/commit/cdfba0f59d6e56b71311677004b1f8a9d8e7f519))
* update in-repo references for the move to brawer/osmdiffs ([#802](https://github.com/brawer/osmdiffs/issues/802)) ([a6ee6e2](https://github.com/brawer/osmdiffs/commit/a6ee6e2d904f61c1c21791fb26831d165e15fcc4))
* **upload:** split S3 into PUBLIC_S3_* and INTERNAL_S3_* buckets ([#793](https://github.com/brawer/osmdiffs/issues/793)) ([30610c7](https://github.com/brawer/osmdiffs/commit/30610c7c91e8652e044aa587bfb7fa61bc6f24cc)), closes [#791](https://github.com/brawer/osmdiffs/issues/791)

## Changelog

Maintained automatically by
[release-please](https://github.com/googleapis/release-please) from
Conventional-Commits PR titles (see
[`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md#pr-titles-conventional-commits)
and [`docs/RELEASING.md`](docs/RELEASING.md)) — don't hand-edit entries for
released versions.

This file starts from the first release cut after release-please was
adopted. For earlier releases (up to and including
[v0.8.3](https://github.com/brawer/osmdiffs/releases/tag/v0.8.3)), see the
[GitHub Releases page](https://github.com/brawer/osmdiffs/releases).
