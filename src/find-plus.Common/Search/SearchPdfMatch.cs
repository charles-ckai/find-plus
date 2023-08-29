using System.Drawing;

namespace find_plus.Common.Search
{
	public class SearchPdfMatch: SearchTextMatch
	{
		
	

		public int PageNumber { get; set; }

		public bool IsPic { get; set; }

		public Rectangle LineRectangle { get; set; }

      

    }
}
