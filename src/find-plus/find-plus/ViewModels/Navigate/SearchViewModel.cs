using ReactiveUI;
using System;

namespace find_plus.ViewModels.Navigate
{
    public class SearchViewModel : ReactiveObject, IRoutableViewModel
    {
        public IScreen HostScreen { get; }
        public string? UrlPathSegment => Guid.NewGuid().ToString().Substring(0, 5);

        public SearchViewModel(IScreen screen)
        {
            HostScreen = screen;
        }
    }
}
