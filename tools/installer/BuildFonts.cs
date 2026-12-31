using System.IO;
using System.Resources;

// WPF resolves these font streams by their lower-case pack URI.
internal static class BuildFonts
{
    static void Main(string[] args)
    {
        using (var bundle = new ResourceWriter(args[1]))
        {
            bundle.AddResource("text/manrope-550.ttf",
                File.OpenRead(Path.Combine(args[0], "Manrope-550.ttf")), true);
            bundle.AddResource("heading/manrope-710.ttf",
                File.OpenRead(Path.Combine(args[0], "Manrope-710.ttf")), true);
        }
    }
}
