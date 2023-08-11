using CommunityToolkit.Mvvm.ComponentModel;

namespace find_plus.Common.Models
{
	public class PdfViewInfo : ObservableObject
    {

        public string Path { get; set; }

        public int InitPage { get; set; }
    }
}
