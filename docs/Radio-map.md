# Radio map

The map draws from local geography. Radio Browser supplies the live station directory and stream URLs. A map marker represents a station with usable coordinates. Stations without coordinates remain available in search and country lists. Nearby lists use an approximate 47 km radius. Clusters indicate mapped streams, not audience size.

## Controls

Drag to pan and use the mouse wheel or the plus and minus buttons to zoom. The globe button returns to the world view. Select a city name to browse nearby stations. Select a numbered group to zoom in or, when close, show its area. A mint dot tunes a single station. Select the current station in the header to find it again.

## Data credits

- Map layers and place names from [Natural Earth](https://www.naturalearthdata.com/), public domain. The 1:10m data is simplified for display. Boundaries reflect this source and are approximate.
- Additional city names, coordinates, country codes and population rankings from [GeoNames](https://www.geonames.org/), [cities15000](https://download.geonames.org/export/dump/cities15000.zip), licensed under [Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/). The index uses ASCII names, filters subdivisions, merges duplicate settlements and rounds coordinates. The GeoNames license applies to that data.
- The [Radio Browser](https://www.radio-browser.info/) directory supplies station data at runtime. The generated map contains no streams or recorded audio.

## Rebuild

Install Python 3.11 or newer, Shapely 2.1 or newer and pyshp 3. Place the following Natural Earth ZIP files in one directory alongside cities15000.zip. Keep each ZIP intact and use the indicated local name.

| Local file | Source |
| --- | --- |
| land.zip | [Land](https://naturalearth.s3.amazonaws.com/10m_physical/ne_10m_land.zip) |
| lakes.zip | [Lakes](https://naturalearth.s3.amazonaws.com/10m_physical/ne_10m_lakes.zip) |
| rivers_lake_centerlines.zip | [Rivers](https://naturalearth.s3.amazonaws.com/10m_physical/ne_10m_rivers_lake_centerlines.zip) |
| admin_0_countries.zip | [Countries](https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_admin_0_countries.zip) |
| admin_0_boundary_lines_land.zip | [National boundaries](https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_admin_0_boundary_lines_land.zip) |
| admin_1_states_provinces_lines.zip | [Regional boundaries](https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_admin_1_states_provinces_lines.zip) |
| populated_places.zip | [Populated places](https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_populated_places.zip) |
| roads.zip | [Roads](https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_roads.zip) |
| urban_areas.zip | [Urban areas](https://naturalearth.s3.amazonaws.com/10m_cultural/ne_10m_urban_areas.zip) |

Run `python tools/pack_radio_atlas.py <data-directory>` from the workspace. It writes the vector tiles and search index under `crates/valkyria-ui/src/overlay_ui/radio`. New source releases can change the number of places.
