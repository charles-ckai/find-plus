namespace find_plus.Common.Search
{
	public class SearchMatchBase
	{
		public string FullPath { get; set; }

		public string BeforeString { get; set; }
		public string MatchString { get; set; }
		public string AfterString { get; set; }
		public int WordIndex { get; set; }
	}
}
