import { describe, expect, it } from "vitest";

import {
  AppearanceSystemIcon,
  ImageDefaultsIcon,
  LanguageIcon,
  OutputFolderIcon,
  ResetIcon,
  VideoDefaultsIcon,
} from "./index";

describe("Settings vault glyph exports", () => {
  it("exports every Settings-specific icon component", () => {
    expect(AppearanceSystemIcon).toBeDefined();
    expect(ImageDefaultsIcon).toBeDefined();
    expect(LanguageIcon).toBeDefined();
    expect(OutputFolderIcon).toBeDefined();
    expect(ResetIcon).toBeDefined();
    expect(VideoDefaultsIcon).toBeDefined();
  });
});
