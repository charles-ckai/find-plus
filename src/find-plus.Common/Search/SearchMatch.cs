using System.Drawing;

namespace find_plus.Common.Search
{
	public class SearchMatch
	{
		public string FullPath { get; set; }
		public string BeforeString { get; set; }

		public string MatchString { get; set; }
		public string AfterString { get; set; }
		public int WordIndex { get; set; }
		public int LineNumber { get; set; }

		public int PageNumber { get; set; }

		public bool IsPic { get; set; }

		public Rectangle LineRectangle { get; set; }

        public SearchInfo SearchInfo { get; set; }

    }
}
