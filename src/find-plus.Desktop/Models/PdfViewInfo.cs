using CommunityToolkit.Mvvm.ComponentModel;

namespace find_plus.Desktop.Models
{
	public class PdfViewInfo : ObservableObject
    {

        public string Path { get; set; }

        public int InitPage { get; set; }
    }
}
