using System.Drawing;

namespace find_plus.Common.Search
{
	public class SearchTextMatch: SearchMatchBase
	{
		
		public string BeforeString { get; set; }
		public string MatchString { get; set; }
		public string AfterString { get; set; }
		public int WordIndex { get; set; }
		public int LineNumber { get; set; }
    }
}
