using Avalonia.Markup.Xaml;
using Avalonia.ReactiveUI;
using find_plus.ViewModels.Navigate;
using ReactiveUI;

namespace find_plus.Views.NavigateViews;

public partial class NavigateView : ReactiveUserControl<NavigateViewModel>
{
    public NavigateView()
    {
        DataContext = new NavigateViewModel();
        this.WhenActivated(disposables =>
        {
            //this.Bind(ViewModel,p=>p.NavigateIcons,o=>o.NaviList.Resources).DisposeWith(disposables);
        });
        AvaloniaXamlLoader.Load(this);
    }

}