using find_plus.Assets.Localization;
using find_plus.Models.Navigates;
using Material.Icons.Avalonia;
using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Reactive;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.ViewModels.Navigate
{

	 
	public class NavigateViewModel : ReactiveObject, IScreen
	{
		
		public RoutingState Router { get; } = new RoutingState();


		public string MyProperty { get; set; } = "333";

        public ObservableCollection<NavigateIconInfo> NavigateIcons { get; set; }=new ObservableCollection<NavigateIconInfo>();

		public ReactiveCommand<Unit, IRoutableViewModel> GoNext { get; }

		
        public NavigateViewModel()
        {
			NavigateIcons.Add(new NavigateIconInfo { index = 0, Tip = Resources.Explorer, Icon = "Stack" });
			NavigateIcons.Add(new NavigateIconInfo { index = 1, Tip = Resources.Search, Icon = "Search" });

			GoNext = ReactiveCommand.CreateFromObservable(
				() => Router.Navigate.Execute(new DirectoryViewModel(this))
			);
		}
    }
}
