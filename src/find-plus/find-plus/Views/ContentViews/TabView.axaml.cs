using Avalonia;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using find_plus.ViewModels.Content;

namespace find_plus.Views.ContentViews;

public partial class TabView : UserControl
{
    public TabView()
    {
        InitializeComponent();
        this.DataContext = new TabViewModel() ;
    }
}