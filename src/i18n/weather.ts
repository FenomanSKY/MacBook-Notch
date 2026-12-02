import { t } from "./index";

export function weatherDescription(code: number): string {
  if (code === 0) return t("wmo_clear");
  if (code === 1) return t("wmo_mostly_clear");
  if (code === 2) return t("wmo_partly_cloudy");
  if (code === 3) return t("wmo_cloudy");
  if (code === 45 || code === 48) return t("wmo_fog");
  if (code >= 51 && code <= 55) return t("wmo_drizzle");
  if (code === 56 || code === 57) return t("wmo_freezing_drizzle");
  if (code >= 61 && code <= 65) return t("wmo_rain");
  if (code === 66 || code === 67) return t("wmo_freezing_rain");
  if (code >= 71 && code <= 77) return t("wmo_snow");
  if (code >= 80 && code <= 82) return t("wmo_showers");
  if (code === 85 || code === 86) return t("wmo_snow_showers");
  if (code === 95) return t("wmo_storm");
  if (code === 96 || code === 99) return t("wmo_hail");
  return t("unavailable_label");
}
