using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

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
