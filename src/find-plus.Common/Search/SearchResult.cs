using CommunityToolkit.Mvvm.ComponentModel;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common.Search
{
	public partial class SearchResult : ObservableObject
	{
		[ObservableProperty]
		public string fullPath;
		[ObservableProperty]
		public string fileName;
		[ObservableProperty]

		public bool isExpanded=true;

        public string DirPath =>string.IsNullOrWhiteSpace(fullPath)?string.Empty : Path.GetDirectoryName(fullPath);
		

		
		[ObservableProperty]
		public ObservableCollection<SearchMatchBase> matchs;
	}
}
