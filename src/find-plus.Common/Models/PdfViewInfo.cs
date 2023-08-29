using CommunityToolkit.Mvvm.ComponentModel;
using find_plus.Common.Search;

namespace find_plus.Common.Models
{
	public class PdfViewInfo : ObservableObject
    {

        public string Path { get; set; }

        public int InitPage { get; set; }

		public List<SearchMatchBase> Matchs { get; set; }

	}
}
