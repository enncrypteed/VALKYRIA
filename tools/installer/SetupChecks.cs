// Compiled only by build.py --preview. No installer payload is loaded.
using System;
using System.IO;
using System.Collections.Generic;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Media;
using System.Windows.Media.Imaging;

internal sealed partial class Setup
{
    void Capture(string dir, string name)
    {
        var root = Get<Border>("Root");
        root.Measure(new Size(680, 492));
        root.Arrange(new Rect(0, 0, 680, 492));
        root.UpdateLayout();
        var bitmap = new RenderTargetBitmap(680, 492, 96, 96, PixelFormats.Pbgra32);
        bitmap.Render(root);
        var encoder = new PngBitmapEncoder();
        encoder.Frames.Add(BitmapFrame.Create(bitmap));
        using (var file = File.Create(Path.Combine(dir, name + ".png"))) encoder.Save(file);
    }

    void CheckScreens(string dir)
    {
        Directory.CreateDirectory(dir);
        var fixture = Path.Combine(dir, "test-" + Guid.NewGuid().ToString("N"));
        SetLanguage("ru");
        SaveFirstRun(fixture, 1, false, false);
        var before = File.ReadAllText(ConfigPath(fixture));
        var parsed = json.Deserialize<Dictionary<string, object>>(before);
        if ((string)parsed["agreement_language"] != "ru" || (string)parsed["agreement_revision"] != BuildInfo.Revision ||
            (bool)parsed["share_online"] || (bool)parsed["share_launch_counts"]) throw new Exception("Invalid fresh configuration");
        SaveFirstRun(fixture, 2, true, true);
        if (File.ReadAllText(ConfigPath(fixture)) != before) throw new Exception("Existing settings changed");
        // A managed installation and a clean install share the same picker.
        installed = fixture;
        Go(Page.Options);
        DirectoryBox.Text = fixture;
        if (DirectoryBox.IsReadOnly || !Btn("Browse").IsEnabled || Validate() == null ||
            Get<Border>("SavedSettings").Visibility != Visibility.Visible)
            throw new Exception("Managed folder is locked");
        Capture(dir, "ru-managed");
        var custom = Directory.CreateDirectory(Path.Combine(dir, "Custom folder")).FullName;
        if (SelectedFolder(custom) != custom || SelectedFolder(fixture) != fixture ||
            SelectedFolder(dir) != Path.Combine(dir, "VALKYRIA") ||
            SelectedFolder(Path.GetPathRoot(dir)) != Path.Combine(Path.GetPathRoot(dir), "VALKYRIA"))
            throw new Exception("Wrong picker destination");
        DirectoryBox.Text = dir;
        if (Validate() != null) throw new Exception("Allowed an unrelated nonempty directory");
        DirectoryBox.Text = custom;
        Check("Agree").IsChecked = true;
        if (!Btn("Next").IsEnabled || Validate() != custom ||
            Text("MoveHint").Visibility != Visibility.Visible ||
            !UseAlternate(BuildInfo.Product, fixture, custom) ||
            UseAlternate(BuildInfo.Product, fixture + "\\", fixture) ||
            UseAlternate(null, null, custom))
            throw new Exception("Could not change managed destination");
        Capture(dir, "ru-relocate");
        Directory.Delete(custom);
        installed = null;
        File.Delete(ConfigPath(fixture));
        Directory.Delete(Path.GetDirectoryName(ConfigPath(fixture)));
        Directory.Delete(fixture);
        var previewPath = Path.Combine(dir, "Example", "VALKYRIA");
        foreach (var lang in packs) {
            var code = lang["code"];
            SetLanguage(code);
            Go(Page.Welcome);
            Capture(dir, code + "-welcome");
            Next();
            if (Btn("Next").IsEnabled) throw new Exception("Missing consent gate");
            DirectoryBox.Text = previewPath;
            Check("Agree").IsChecked = true;
            if (!Btn("Next").IsEnabled) throw new Exception("Valid choice disabled");
            DirectoryBox.Text = @"C:\";
            if (Btn("Next").IsEnabled) throw new Exception("Invalid path accepted");
            // The real installation may already contain files. Preview a fresh destination.
            DirectoryBox.Text = previewPath;
            if (!Btn("Next").IsEnabled || Get<StackPanel>("Sharing").Visibility != Visibility.Visible)
                throw new Exception("Fresh install options did not recover after an invalid path");
            Check("Agree").IsChecked = false;
            Capture(dir, code + "-options");
            if (Text("BrowseLabel").ActualWidth == 0 || !Btn("Browse").IsEnabled)
                throw new Exception("Missing Browse button");
            installed = Path.Combine(dir, "Previous");
            Validate();
            Capture(dir, code + "-move");
            installed = null;
            Validate();
            if (Get<StackPanel>("Options").DesiredSize.Height + Get<StackPanel>("Consent").DesiredSize.Height > 360)
                throw new Exception("Layout overflow " + code);
            foreach (var key in new[] {"terms", "eula", "privacy"}) {
                Document(key);
                if (Text("Body").Text.Length < 500) throw new Exception(key);
                if (code == "ru") Capture(dir, code + "-" + key);
                Back();
            }
            if (code == "ru") {
                Go(Page.Welcome);
                Show("Choices", true);
                Capture(dir, code + "-languages");
                Go(Page.Options);
                Check("Agree").IsChecked = true;
                Capture(dir, code + "-ready");
                Go(Page.Installing);
                Capture(dir, code + "-installing");
                Text("StatusText").Text = labels["complete"];
                Text("Detail").Text = DirectoryBox.Text;
                Go(Page.Complete);
                Capture(dir, code + "-complete");
            }
        }
    }
}
