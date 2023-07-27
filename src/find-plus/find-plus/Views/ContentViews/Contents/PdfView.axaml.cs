using Avalonia;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using find_plus.Controls;
using find_plus.Controls.Models;
using find_plus.Controls.Views;
using find_plus.NativeControls.Win;
using System.Windows.Controls;

namespace find_plus.Views.ContentViews.Contents;

public partial class PdfView : UserControl
{

    private PdfViewInfo _pdfViewInfo { get; set; }
    public PdfView(PdfViewInfo pdfViewInfo)
    {
        _pdfViewInfo=pdfViewInfo;
        InitializeComponent();
    }

    protected override void OnInitialized()
    {
        base.OnInitialized();
        Embed embedSample = new Embed(new EmbedWin(new PdfViewer(_pdfViewInfo)));
       
        contentControl.Content = embedSample;
    }
}